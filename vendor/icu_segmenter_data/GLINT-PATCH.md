# Glint size patch

Upstream: ICU4X icu_segmenter_data 2.4.0, obtained from the published crate.
Modified by the Glint project on 2026-12-25. The license notice is retained.

Slint's text layout always enables word dictionaries for Chinese, Japanese,
Thai, Lao, Khmer and Burmese. They took 3 MB, a fifth of glint.exe. This copy
leaves them out, and icu_segmenter goes on without a dictionary it cannot find.
All rules for lines, words and characters are unchanged.

Chinese and Japanese behave as before: they wrap by rules, and Slint's input
fields never used the dictionary to select or move by words. A run of Thai, Lao,
Khmer or Burmese is now kept together when a line wraps, and is split at any
character only when it is wider than the line.

Modified files:
- data/segmenter_dictionary_auto_v2.rs.data: Chinese and Japanese words.
- data/segmenter_dictionary_extended_v2.rs.data: words of the other scripts.
- data/segmenter_lstm_auto_v1.rs.data: models of the other scripts,
  which this build does not use.

Copy the new data and repeat this when Slint updates icu_segmenter. Do not edit
Cargo's shared package cache.
