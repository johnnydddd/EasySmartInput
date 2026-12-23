//! Offline Laya choice inference using the ONNX Runtime C API via ort.
//! The input layout and choice rendering follow EdgeJev 0.3.2 (Apache-2.0).
//! https://github.com/yzfly/edgejev

use ort::{
    ep,
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    error::Error,
    io::{self, BufRead, Write},
    path::Path,
};
use tokenizers::Tokenizer;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const PROMPT: &str = "依台灣繁體中文上下文，選擇最符合語意且常用的同音字詞填入空格，避免生僻字。";

#[derive(Deserialize)]
struct ModelConfig {
    backend: String,
    runtime: String,
    onnx_file: String,
    max_len: usize,
    head_max_len: usize,
    cls_id: i64,
    sep_id: i64,
    mask_id: i64,
    mask_token: String,
    temperature: Vec<f64>,
    #[serde(default)]
    temperature_by_options: std::collections::HashMap<String, f64>,
}

#[derive(Deserialize)]
struct Request {
    revision: u64,
    left: String,
    right: String,
    options: Vec<String>,
}

#[derive(Serialize)]
struct Decision {
    revision: u64,
    choice: usize,
    probability: f64,
    margin: f64,
}

fn meaning(option: &str) -> &str {
    match option {
        "在" => "表示目前的動作、處所或時間",
        "再" => "表示下一次、重複、接著",
        "已" => "事情已經完成或發生",
        "以" => "使用某種手段、依據或目的",
        "做" => "執行、從事或製作某件事",
        "作" => "創作、作為或形成",
        "的" => "修飾名詞或表明所屬",
        "得" => "描述動作完成的程度或結果",
        "地" => "修飾後面動作的方式",
        "部署" => "安排軟體、系統或資源到執行環境",
        "部屬" => "受上級管轄的人員",
        _ => option,
    }
}

struct Ranker {
    config: ModelConfig,
    tokenizer: Tokenizer,
    session: Session,
}

impl Ranker {
    fn load(model: &Path, env: &ort::environment::Environment) -> Result<Self> {
        let config: ModelConfig =
            serde_json::from_slice(&std::fs::read(model.join("edgejev.json"))?)?;
        if config.backend != "laya"
            || config.runtime != "onnx"
            || config.onnx_file != "model.onnx"
            || config.max_len != 1024
            || config.head_max_len != 256
            || config.temperature.is_empty()
        {
            return Err("Unsupported Laya model configuration".into());
        }
        let tokenizer = Tokenizer::from_file(model.join("tokenizer.json"))
            .map_err(|error| error.to_string())?;
        let session = Session::builder(env)?
            .with_execution_providers([ep::CPU::default()
                .with_arena_allocator(true)
                .build()
                .error_on_failure()])?
            .with_intra_threads(4)?
            .with_inter_threads(1)?
            .with_parallel_execution(false)?
            .with_optimization_level(GraphOptimizationLevel::All)?
            .with_intra_op_spinning(false)?
            .with_inter_op_spinning(false)?
            .commit_from_file(model.join(&config.onnx_file))?;
        Ok(Self {
            config,
            tokenizer,
            session,
        })
    }

    fn encode(&self, text: &str) -> Result<Vec<i64>> {
        let sanitized = text.replace(&self.config.mask_token, " ");
        let encoded = self
            .tokenizer
            .encode(sanitized, false)
            .map_err(|error| error.to_string())?;
        Ok(encoded.get_ids().iter().map(|&id| i64::from(id)).collect())
    }

    // Layout: [CLS] choice instruction [SEP] [MASK] option ... [SEP]
    // context [SEP]. Keep EdgeJev's head and per-option token budgets.
    fn inputs(&self, request: &Request) -> Result<(Vec<i64>, Vec<i64>)> {
        let cfg = &self.config;
        let mut head = self.encode(&format!("choice question: {PROMPT}"))?;
        let mut options = Vec::with_capacity(request.options.len());
        for option in &request.options {
            let mut ids = vec![cfg.mask_id];
            ids.extend(
                self.encode(&format!(" {option}: {}", meaning(option)))?
                    .into_iter()
                    .take(48),
            );
            options.push(ids);
        }
        let mut budget = cfg
            .head_max_len
            .saturating_sub(options.iter().map(Vec::len).sum());
        if budget < 16 {
            let per = ((cfg.head_max_len - 16) / options.len()).max(4);
            for option in &mut options {
                option.truncate(per);
            }
            budget = cfg
                .head_max_len
                .saturating_sub(options.iter().map(Vec::len).sum());
        }
        head.truncate(budget.max(8));
        let mut ids = vec![cfg.cls_id];
        ids.extend(head);
        ids.push(cfg.sep_id);
        let mut markers = Vec::with_capacity(options.len());
        for option in options {
            markers.push(ids.len() as i64);
            ids.extend(option);
        }
        ids.push(cfg.sep_id);
        let state = format!("{}＿{}", request.left, request.right);
        let room = cfg.max_len.saturating_sub(ids.len() + 1);
        ids.extend(self.encode(&state)?.into_iter().take(room));
        ids.push(cfg.sep_id);
        if ids.len() > cfg.max_len {
            ids.truncate(cfg.max_len);
        }
        if markers.iter().any(|&index| index as usize >= ids.len()) {
            return Err("Option markers out of bounds".into());
        }
        Ok((ids, markers))
    }

    fn choose(&mut self, request: Request) -> Result<Decision> {
        if request.left.chars().count() > 48
            || request.right.chars().count() > 48
            || !(2..=6).contains(&request.options.len())
            || request
                .options
                .iter()
                .any(|opt| !(1..=4).contains(&opt.chars().count()))
            || request.options.iter().collect::<HashSet<_>>().len() != request.options.len()
        {
            return Err("Invalid request".into());
        }
        let count = request.options.len();
        let (ids, markers) = self.inputs(&request)?;
        let len = ids.len();
        let outputs = self.session.run(ort::inputs! {
            "input_ids" => Tensor::from_array(([1, len], ids))?,
            "attention_mask" => Tensor::from_array(([1, len], vec![1_i64; len]))?,
            "marker_pos" => Tensor::from_array(([1, count], markers))?,
            "marker_mask" => Tensor::from_array(([1, count], vec![true; count]))?,
            "qtype" => Tensor::from_array(([1], vec![0_i64]))?
        })?;
        let (_, values) = outputs[0].try_extract_tensor::<f32>()?;
        let logits = values.get(..count).ok_or("Invalid model output")?;
        if logits.iter().any(|v| !v.is_finite()) {
            return Err("Non-finite logits".into());
        }
        let bucket = if count <= 2 {
            "choice:2"
        } else if count <= 5 {
            "choice:3-5"
        } else {
            "choice:6-10"
        };
        let temperature = self
            .config
            .temperature_by_options
            .get(bucket)
            .copied()
            .unwrap_or(self.config.temperature[0])
            .max(0.001) as f32;
        let max = logits
            .iter()
            .map(|&v| v / temperature)
            .fold(f32::NEG_INFINITY, f32::max);
        let weights: Vec<f32> = logits
            .iter()
            .map(|&v| (v / temperature - max).exp())
            .collect();
        let total: f32 = weights.iter().sum();
        let probabilities: Vec<f64> = weights.iter().map(|&w| f64::from(w / total)).collect();
        // Match NumPy argmax: the first option wins a tie.
        let mut choice = 0;
        for i in 1..count {
            if probabilities[i] > probabilities[choice] {
                choice = i;
            }
        }
        let round = |value: f64| (value * 10000.0).round() / 10000.0;
        let probability = round(probabilities[choice]);
        let original = round(probabilities[0]);
        Ok(Decision {
            revision: request.revision,
            choice,
            probability,
            margin: (probability - original).max(0.0),
        })
    }
}

fn send(output: &mut impl Write, value: &impl Serialize) -> Result<()> {
    serde_json::to_writer(&mut *output, value)?;
    writeln!(output)?;
    output.flush()?;
    Ok(())
}

fn run() -> Result<()> {
    let model = std::env::args_os()
        .nth(1)
        .ok_or("Missing model directory")?;
    let executable = std::env::current_exe()?;
    let library = executable
        .parent()
        .ok_or("Missing executable directory")?
        .join("libonnxruntime.dylib");
    let env = ort::init_from(library)?.with_telemetry(false).build()?;
    let mut ranker = Ranker::load(Path::new(&model), &env)?;
    // Initialize CPU kernels before reporting readiness. These fixed
    // synthetic requests never contain data from the user's input.
    for options in [vec!["在", "再"], vec!["次", "賜", "廁", "刺", "伺", "莿"]] {
        ranker.choose(Request {
            revision: 0,
            left: "本機模型".to_owned(),
            right: "測試".to_owned(),
            options: options.into_iter().map(str::to_owned).collect(),
        })?;
    }

    let input = io::stdin();
    let mut output = io::stdout().lock();
    send(
        &mut output,
        &serde_json::json!({"ready": true, "provider": "CPUExecutionProvider"}),
    )?;
    for line in input.lock().lines() {
        let line = line?;
        let result = if line.len() <= 8192 {
            serde_json::from_str::<Request>(&line)
                .map_err(Into::into)
                .and_then(|request| ranker.choose(request))
        } else {
            Err("Request too large".into())
        };
        match result {
            Ok(decision) => send(&mut output, &decision)?,
            Err(_) => send(
                &mut output,
                &serde_json::json!({"error": "Inference failed"}),
            )?,
        }
    }
    Ok(())
}

fn main() {
    if run().is_err() {
        eprintln!("EasySmartInput AI CPU worker failed to initialize or communicate.");
        std::process::exit(1);
    }
}
