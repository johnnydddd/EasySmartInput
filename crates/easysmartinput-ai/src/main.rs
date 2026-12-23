//! CKIP BERT masked-language-model candidate ranking on Apple Metal.
//! The input is the actual surrounding text and an explicit mask slot.
//! No prompt, candidate descriptions, generated text, or decision head.

use candle_core::{DType, Device, Module, Tensor, D};
use candle_nn::{Embedding, LayerNorm, VarBuilder};
use candle_transformers::models::bert::{BertEncoder, BertOnlyMLMHead, Config};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    error::Error,
    io::{self, BufRead, Write},
    path::Path,
};
use tokenizers::{
    models::wordpiece::WordPiece, normalizers::bert::BertNormalizer,
    pre_tokenizers::bert::BertPreTokenizer, Tokenizer,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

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
    /// Probabilities are in the same order as the input candidate list.
    probabilities: Vec<f64>,
}

fn candidate_distribution(scores: &[f32], valid: &[bool]) -> Result<Vec<f64>> {
    if scores.len() != valid.len() || !valid.first().copied().unwrap_or(false) {
        return Err("Original candidate cannot be scored".into());
    }
    let max = scores
        .iter()
        .zip(valid)
        .filter(|(_, valid)| **valid)
        .map(|(&score, _)| score)
        .fold(f32::NEG_INFINITY, f32::max);
    if !max.is_finite()
        || scores
            .iter()
            .zip(valid)
            .any(|(score, valid)| *valid && !score.is_finite())
    {
        return Err("Invalid masked scores".into());
    }
    let mut probabilities: Vec<f64> = scores
        .iter()
        .zip(valid)
        .map(|(&score, &valid)| {
            if valid {
                f64::from(score - max).exp()
            } else {
                0.0
            }
        })
        .collect();
    let total: f64 = probabilities.iter().sum();
    for probability in &mut probabilities {
        *probability /= total;
    }
    Ok(probabilities)
}

/// The original BertForMaskedLM checkpoint, evaluated without input padding.
/// Only masked hidden states need the vocabulary projection.
struct MaskedBert {
    word_embeddings: Embedding,
    position_embeddings: Embedding,
    type_embeddings: Embedding,
    layer_norm: LayerNorm,
    encoder: BertEncoder,
    head: BertOnlyMLMHead,
}

impl MaskedBert {
    fn load(weights: VarBuilder, config: &Config) -> candle_core::Result<Self> {
        let embeddings = weights.pp("bert.embeddings");
        Ok(Self {
            word_embeddings: candle_nn::embedding(
                config.vocab_size,
                config.hidden_size,
                embeddings.pp("word_embeddings"),
            )?,
            position_embeddings: candle_nn::embedding(
                config.max_position_embeddings,
                config.hidden_size,
                embeddings.pp("position_embeddings"),
            )?,
            type_embeddings: candle_nn::embedding(
                config.type_vocab_size,
                config.hidden_size,
                embeddings.pp("token_type_embeddings"),
            )?,
            layer_norm: candle_nn::layer_norm(
                config.hidden_size,
                config.layer_norm_eps,
                embeddings.pp("LayerNorm"),
            )?,
            encoder: BertEncoder::load(weights.pp("bert.encoder"), config)?,
            head: BertOnlyMLMHead::load(weights.pp("cls"), config)?,
        })
    }

    fn masked_logits(
        &self,
        input: &Tensor,
        start: usize,
        length: usize,
    ) -> candle_core::Result<Tensor> {
        let (_, sequence_len) = input.dims2()?;
        let token_types = Tensor::zeros((1, sequence_len), DType::U32, input.device())?;
        let positions = Tensor::arange(0u32, sequence_len as u32, input.device())?;
        let words = self.word_embeddings.forward(input)?;
        let embeddings = (&words + self.type_embeddings.forward(&token_types)?)?
            .broadcast_add(&self.position_embeddings.forward(&positions)?)?;
        let embeddings = self.layer_norm.forward(&embeddings)?;
        // Every token is visible. A zero additive mask avoids the f32::MIN
        // sentinel being cast to infinity when using FP16.
        let attention = Tensor::zeros((1, 1, 1, sequence_len), embeddings.dtype(), input.device())?;
        let hidden = self.encoder.forward(&embeddings, &attention)?;
        self.head
            .forward(&hidden.narrow(1, start, length)?.contiguous()?)
    }
}

struct Ranker {
    model: MaskedBert,
    tokenizer: Tokenizer,
    device: Device,
    cls: u32,
    sep: u32,
    mask: u32,
    unk: u32,
    max_len: usize,
}

impl Ranker {
    fn load(directory: &Path) -> Result<Self> {
        let config: Config =
            serde_json::from_slice(&std::fs::read(directory.join("config.json"))?)?;
        let vocab = directory.join("vocab.txt");
        let wordpiece = WordPiece::from_file(vocab.to_str().ok_or("Invalid vocabulary path")?)
            .unk_token("[UNK]".to_owned())
            .build()
            .map_err(|e| e.to_string())?;
        let mut tokenizer = Tokenizer::new(wordpiece);
        // Standard uncased BertTokenizerFast normalization and Chinese
        // character splitting, using the CKIP checkpoint's own vocabulary.
        tokenizer
            .with_normalizer(Some(BertNormalizer::new(true, true, None, true)))
            .map_err(|e| e.to_string())?;
        tokenizer.with_pre_tokenizer(Some(BertPreTokenizer));
        let token = |name| {
            tokenizer
                .token_to_id(name)
                .ok_or("Missing BERT special token")
        };
        let (cls, sep, mask, unk) = (
            token("[CLS]")?,
            token("[SEP]")?,
            token("[MASK]")?,
            token("[UNK]")?,
        );
        let device = Device::new_metal(0)?;
        let weights =
            VarBuilder::from_pth(directory.join("pytorch_model.bin"), DType::F16, &device)?;
        let model = MaskedBert::load(weights, &config)?;
        Ok(Self {
            model,
            tokenizer,
            device,
            cls,
            sep,
            mask,
            unk,
            max_len: config.max_position_embeddings,
        })
    }

    fn context_ids(&self, text: &str) -> Result<Vec<u32>> {
        let encoding = self
            .tokenizer
            .encode(text, false)
            .map_err(|e| e.to_string())?;
        Ok(encoding.get_ids().to_vec())
    }

    fn candidate_ids(&self, text: &str) -> Option<Vec<u32>> {
        text.chars()
            .map(|character| {
                self.tokenizer
                    .token_to_id(&character.to_string())
                    .filter(|id| *id != self.unk)
            })
            .collect()
    }

    fn choose(&self, request: Request) -> Result<Decision> {
        let count = request.options.len();
        let length = request
            .options
            .first()
            .map_or(0, |text| text.chars().count());
        if request.left.chars().count() > 48
            || request.right.chars().count() > 48
            || !(2..=6).contains(&count)
            || !(1..=4).contains(&length)
            || request
                .options
                .iter()
                .any(|option| option.chars().count() != length)
            || request.options.iter().collect::<HashSet<_>>().len() != count
        {
            return Err("Invalid candidate request".into());
        }
        let candidates: Vec<_> = request
            .options
            .iter()
            .map(|option| self.candidate_ids(option))
            .collect();
        let valid: Vec<bool> = candidates.iter().map(Option::is_some).collect();
        if !valid[0] {
            return Err("Original candidate is outside the CKIP vocabulary".into());
        }

        let left = self.context_ids(&request.left)?;
        let right = self.context_ids(&request.right)?;
        let mut ids = Vec::with_capacity(left.len() + length + right.len() + 2);
        ids.push(self.cls);
        ids.extend(left);
        let start = ids.len();
        ids.extend(std::iter::repeat_n(self.mask, length));
        ids.extend(right);
        ids.push(self.sep);
        if ids.len() > self.max_len {
            return Err("Context exceeds BERT position limit".into());
        }
        let input = Tensor::new(ids.as_slice(), &self.device)?.unsqueeze(0)?;
        // One forward pass supplies all target-mask vocabulary logits.
        let masked = self
            .model
            .masked_logits(&input, start, length)?
            .squeeze(0)?
            .to_dtype(DType::F32)?;
        let token_scores = if length == 1 {
            masked
        } else {
            candle_nn::ops::log_softmax(&masked, D::Minus1)?
        };
        // Gather the candidate token at each mask position, then add the
        // positional log-probabilities for multi-character words.
        let mut gather_ids = Vec::with_capacity(length * count);
        for position in 0..length {
            for candidate in &candidates {
                gather_ids.push(candidate.as_ref().map_or(self.unk, |ids| ids[position]));
            }
        }
        let indices = Tensor::from_vec(gather_ids, (length, count), &self.device)?;
        let scores = token_scores.gather(&indices, 1)?.sum(0)?.to_vec1::<f32>()?;
        let probabilities = candidate_distribution(&scores, &valid)?;
        let mut choice = 0;
        for i in 1..count {
            if probabilities[i] > probabilities[choice] {
                choice = i;
            }
        }
        let probability = probabilities[choice];
        Ok(Decision {
            revision: request.revision,
            choice,
            probability,
            margin: (probability - probabilities[0]).max(0.0),
            probabilities,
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
    let directory = std::env::args_os()
        .nth(1)
        .ok_or("Missing model directory")?;
    let ranker = Ranker::load(Path::new(&directory))?;
    // Fixed synthetic inputs initialize the GPU kernels before the ready handshake.
    ranker.choose(Request {
        revision: 0,
        left: "我".to_owned(),
        right: "寫程式".to_owned(),
        options: vec!["在".to_owned(), "再".to_owned()],
    })?;
    ranker.choose(Request {
        revision: 0,
        left: "今天".to_owned(),
        right: "完成工作".to_owned(),
        options: vec!["必須".to_owned(), "必需".to_owned()],
    })?;
    let mut output = io::stdout().lock();
    send(
        &mut output,
        &serde_json::json!({"ready":true,"provider":"CandleMetal","model":"ckiplab/bert-base-chinese"}),
    )?;
    for line in io::stdin().lock().lines() {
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
                &serde_json::json!({"error":"Inference failed"}),
            )?,
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("EasySmartInput CKIP MLM worker failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn softmax_is_restricted_to_candidates() {
        let probabilities =
            candidate_distribution(&[2.0, 1.0, 100.0], &[true, true, false]).unwrap();
        assert!((probabilities[0] - 0.7310586).abs() < 1e-6);
        assert_eq!(probabilities[2], 0.0);
        assert!((probabilities.iter().sum::<f64>() - 1.0).abs() < 1e-10);
    }

    #[test]
    #[ignore = "Run with ESI_CKIP_MODEL pointing to the verified official checkpoint"]
    fn ckiplab_metal_single_and_multi_character_choices() {
        let directory = std::env::var("ESI_CKIP_MODEL").expect("Missing model directory");
        let ranker = Ranker::load(Path::new(&directory)).unwrap();
        // Reference probabilities from the original full-vocabulary FP32
        // CKIP implementation, before restricting the head to masked positions.
        for (left, right, options, expected, reference_probability) in [
            ("我", "寫程式", ["在", "再"], 0, 0.992896),
            ("請", "試一次", ["在", "再"], 1, 0.999984),
            ("今天", "完成這項工作", ["必須", "必需"], 0, 0.848091),
            ("食物是生活的", "品", ["必須", "必需"], 1, 0.957757),
        ] {
            let decision = ranker
                .choose(Request {
                    revision: 1,
                    left: left.into(),
                    right: right.into(),
                    options: options.into_iter().map(str::to_owned).collect(),
                })
                .unwrap();
            println!("{left}＿{right}: {:?}", decision.probabilities);
            assert_eq!(decision.choice, expected, "{left}＿{right}");
            assert!((decision.probabilities.iter().sum::<f64>() - 1.0).abs() < 1e-10);
            assert!((decision.probability - reference_probability).abs() < 0.02);
        }
    }
}
