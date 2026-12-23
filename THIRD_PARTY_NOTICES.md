# Third-party notices

EasySmartInput uses chewing 0.13.1, Copyright the libchewing contributors,
under LGPL-2.1-or-later. Its corresponding source is available at
https://codeberg.org/chewing/libchewing/src/tag/v0.13.1.

Bundled Chinese word/phrase dictionaries and symbol tables come from
libchewing-data revision bfba418ea8a4bd2fe10b9bf80b4bf81ec01af5f4,
Copyright the libchewing Core Team, under LGPL-2.1-or-later:
https://codeberg.org/chewing/libchewing-data.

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

The original model checkpoint is downloaded separately from its upstream repository on demand. All five checkpoint and tokenizer files are SHA-256 verified. The Rust inference helper uses Candle with Metal and the Tokenizers library; applicable licenses are included in the helper directory.

Traditional Chinese orthography filtering uses OpenCC ver.1.1.9 STCharacters and STPhrases data (Apache-2.0), https://github.com/BYVoid/OpenCC/tree/ver.1.1.9/data/dictionary. License included in dictionaries/opencc/LICENSE.
