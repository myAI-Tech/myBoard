# Word lists

`en.txt`: English words, most used first, for swipe typing (`core/src/glide.rs`). It stays on
the device: matching a slide across the keys to a word happens there, and nothing is sent
anywhere.

Source: [top-english-wordlists](https://github.com/david47k/top-english-wordlists) by
david47k (the top 20,000 lowercase words), compiled from the
[Google Books Ngram](https://books.google.com/ngrams) English data set, version 20120701,
years 1950 to 2012. Licensed under the
[Creative Commons Attribution 3.0 Unported License](https://creativecommons.org/licenses/by/3.0/).

Changed from the original: only plain a to z words are kept; single letters other than a
and i, uncommon two-letter words and roman numerals are left out; and slurs are removed so
they are never suggested. The order is unchanged.
