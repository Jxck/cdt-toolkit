use std::collections::HashMap;

use super::SourceFile;

// Identifier of a qualifying slice; None marks a position whose slice is not shared enough.
pub type SliceId = Option<usize>;

// The corpus re-expressed as slice IDs, so block scoring works on integers instead of bytes.
pub struct SliceIndex {
    // For each file, the slice ID starting at every byte position.
    pub files: Vec<Vec<SliceId>>,
    // Document frequency of each slice, indexed by slice ID.
    pub scores: Vec<usize>,
}

struct Frequency {
    documents: usize,
    last_file: usize,
}

// Find the slices shared by at least min_frequency files and map every file onto their IDs.
pub fn index_slices(
    sources: &[SourceFile],
    slice_length: usize,
    min_frequency: usize,
    verbose: bool,
) -> SliceIndex {
    // Count document frequency per slice, not raw occurrences, to favor cross-file reuse.
    let mut frequencies = HashMap::<&[u8], Frequency>::new();
    for (file_index, source) in sources.iter().enumerate() {
        if source.data.len() < slice_length {
            continue;
        }
        for slice in source.data.windows(slice_length) {
            frequencies
                .entry(slice)
                .and_modify(|frequency| {
                    if frequency.last_file != file_index {
                        frequency.documents += 1;
                        frequency.last_file = file_index;
                    }
                })
                .or_insert(Frequency {
                    documents: 1,
                    last_file: file_index,
                });
        }
        if verbose {
            eprintln!(
                "  counted {}/{}: {}",
                file_index + 1,
                sources.len(),
                source.rel_path
            );
        }
    }

    let mut qualifying = frequencies
        .into_iter()
        .filter(|(_, frequency)| frequency.documents >= min_frequency)
        .map(|(slice, frequency)| (slice, frequency.documents))
        .collect::<Vec<_>>();
    // HashMap order is random, so sort to give every slice a reproducible ID.
    qualifying.sort_unstable_by_key(|(slice, _)| *slice);

    let scores = qualifying.iter().map(|(_, score)| *score).collect();
    let ids = qualifying
        .into_iter()
        .enumerate()
        .map(|(id, (slice, _))| (slice, id))
        .collect::<HashMap<_, _>>();
    let files = sources
        .iter()
        .map(|source| {
            source
                .data
                .windows(slice_length)
                .map(|slice| ids.get(slice).copied())
                .collect()
        })
        .collect();

    SliceIndex { files, scores }
}
