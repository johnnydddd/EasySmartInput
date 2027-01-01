# Third-party notices

EasySmartInput uses chewing 0.13.1, Copyright the libchewing contributors,
under LGPL-2.1-or-later. Its corresponding source is available at
https://codeberg.org/chewing/libchewing/src/tag/v0.13.1.

Bundled Chinese word/phrase dictionaries and symbol tables come from
libchewing-data revision bfba418ea8a4bd2fe10b9bf80b4bf81ec01af5f4,
Copyright the libchewing Core Team, under LGPL-2.1-or-later:
https://codeberg.org/chewing/libchewing-data.

The 一般常用詞 pack includes selected readings from the same libchewing-data revision under LGPL-2.1-or-later, supplemented with daily expressions. The editable readings are in resources/dictionaries/domains.tsv (bit 20).

EasySmartInput adds developer vocabulary from resources/dictionaries/developer.csv to the upstream phrase dictionary.

The dictionary preparation script preserves the LGPL text in the app resources.
Sources and checksums are recorded in resources/dictionaries/manifest.json.
Development builds are statically linked; any public distribution must also
provide the material required by the applicable LGPL license, including a
practical relinking path. A development ad hoc signature is not Apple notarization.

Other Rust dependencies retain their individual licenses as recorded in
Cargo.lock and the notices packaged by the release process.

## Local AI (optional)

CKIP BERT (ckiplab/bert-base-chinese, revision efe27bb4a9373384e0120ffe1cf327714ceb61bf), GPL-3.0: https://huggingface.co/ckiplab/bert-base-chinese

The AI build converts the SHA-256-verified upstream checkpoint to FP16 Core ML
format and includes the compiled model and original vocabulary in a separate
model download. The original checkpoint is available from the pinned revision above
at https://huggingface.co/ckiplab/bert-base-chinese/tree/efe27bb4a9373384e0120ffe1cf327714ceb61bf.
Model build and conversion sources are in `scripts/build-ai.sh`,
`scripts/ai/prepare-coreml-checkpoint.py`, and `scripts/ai/coreml-comparison/convert.py`.
The GPL-3.0 text is included in the model archive.

The optional Windows ONNX model uses the same verified CKIP BERT revision.
The associated conversion and punctuation training sources are
`scripts/ai/build-onnx-model.py` and `scripts/ai/punctuation_training.py`.
The ZIP carries the GPL-3.0 license and checkpoint source link. It is built and
distributed separately from the Windows MSI.

The Windows MSI includes ONNX Runtime DirectML 1.24.4 (MIT) and the
Microsoft DirectML 1.15.4 redistributable. The license and third-party notices
from the pinned Microsoft NuGet packages are included under `resources/ai`.

MacBERT Large TW (sk20220/easysmartinput-macbert-large-zh-tw, revision 8053a8a89e793caf3128253fa4171f25306d1ed9), Apache-2.0: https://huggingface.co/sk20220/easysmartinput-macbert-large-zh-tw

MacBERT Large (hfl/chinese-macbert-large, revision 1cf2677c782975600ce58e2961656b1b29eddbae), Apache-2.0: https://huggingface.co/hfl/chinese-macbert-large

The optional advanced 325M model attaches a 6-class punctuation classification head
and converts the weights to INT8 Core ML format via `scripts/build-ai.sh --tier advanced`
and `scripts/ai/build-coreml-model.py`.

Traditional Chinese orthography filtering uses OpenCC ver.1.1.9 STCharacters and STPhrases data (Apache-2.0), https://github.com/BYVoid/OpenCC/tree/ver.1.1.9/data/dictionary. License included in dictionaries/opencc/LICENSE.


## Professional dictionaries

The Traditional Chinese terms in `resources/dictionaries/domains.tsv` are
adapted from the National Academy for Educational Research (國家教育研究院)
academic terminology datasets under the [Open Government Data License, version 1.0](https://data.gov.tw/license).
Chinese names were extracted, filtered, combined and deduplicated.
Phonetic readings were assigned automatically using libchewing-data
and local supplements. The libchewing-data attribution and license above apply.
The second column is a decimal membership mask, in the following order
from the least significant bit. The original four packs retain their earlier settings.

- 軟體開發 (120,993) [15416](https://data.gov.tw/dataset/15416), [15407](https://data.gov.tw/dataset/15407)
- 金融投資 (7,162) [15405](https://data.gov.tw/dataset/15405)
- 醫療 (35,015) [15460](https://data.gov.tw/dataset/15460), [14549](https://data.gov.tw/dataset/14549), [15363](https://data.gov.tw/dataset/15363)
- 法律與行政 (3,941) [15262](https://data.gov.tw/dataset/15262)
- 會計 (3,876) [15404](https://data.gov.tw/dataset/15404)
- 企業管理與行銷 (13,466) [15440](https://data.gov.tw/dataset/15440), [15212](https://data.gov.tw/dataset/15212)
- 電子工程 (101,281) [15415](https://data.gov.tw/dataset/15415)
- 電機工程 (170,199) [15418](https://data.gov.tw/dataset/15418)
- 通訊工程 (9,989) [15398](https://data.gov.tw/dataset/15398)
- 機械與航太 (127,675) [15447](https://data.gov.tw/dataset/15447), [15365](https://data.gov.tw/dataset/15365)
- 土木工程 (26,596) [14709](https://data.gov.tw/dataset/14709)
- 數學 (15,807) [15443](https://data.gov.tw/dataset/15443)
- 統計學 (11,054) [15370](https://data.gov.tw/dataset/15370)
- 物理學 (19,462) [15317](https://data.gov.tw/dataset/15317)
- 化學 (24,657) [14845](https://data.gov.tw/dataset/14845)
- 生命科學與生態 (12,182) [15213](https://data.gov.tw/dataset/15213), [15246](https://data.gov.tw/dataset/15246)
- 藥學 (4,748) [15462](https://data.gov.tw/dataset/15462)
- 心理學 (11,520) [15167](https://data.gov.tw/dataset/15167)
- 教育學 (3,216) [15367](https://data.gov.tw/dataset/15367), [15369](https://data.gov.tw/dataset/15369)
- 新聞傳播 (13,855) [15403](https://data.gov.tw/dataset/15403)

The syllable list in `resources/dictionaries/zhuyin-syllables.txt` is derived from the pinned libchewing-data character dictionary and follows its attribution and license.
