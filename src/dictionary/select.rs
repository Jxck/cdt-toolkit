use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};
use std::io::Write;
use std::ops::Range;

use super::ranges::{add_range, subtract_ranges};
use super::slices::{SliceId, SliceIndex};

// The best block a file could offer when it was scored at the given generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Candidate {
    score: usize,
    file_index: usize,
    position: usize,
    generation: usize,
}

impl Ord for Candidate {
    // Highest score first, then lowest file and position, so selection stays deterministic.
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |candidate: &Self| {
            (
                candidate.score,
                Reverse(candidate.file_index),
                Reverse(candidate.position),
                candidate.generation,
            )
        };
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct Selector {
    files: Vec<Vec<SliceId>>,
    // Remaining value of each slice; drops to 0 once a selected block carries it.
    active_scores: Vec<usize>,
    // Byte ranges already claimed per file, sorted and disjoint.
    selected: Vec<Vec<Range<usize>>>,
    slice_length: usize,
    // Number of slice positions inside one full-length block.
    window_span: usize,
    // Bumped whenever active_scores changes, which makes older candidates stale.
    generation: usize,
}

impl Selector {
    // Slice positions one block covers in this file; a file shorter than a block is one whole block.
    fn window_span(&self, file_index: usize) -> usize {
        self.window_span.min(self.files[file_index].len())
    }

    // Score every window of a file by the unique active slices it covers and keep the first best.
    fn best_candidate(&self, file_index: usize) -> Candidate {
        let slice_ids = &self.files[file_index];
        let window_span = self.window_span(file_index);
        let mut best = Candidate {
            score: 0,
            file_index,
            position: 0,
            generation: self.generation,
        };

        let mut counts = HashMap::<usize, usize>::new();
        let mut score = 0;
        for (right, entering) in slice_ids.iter().enumerate() {
            if let Some(id) = *entering {
                let count = counts.entry(id).or_insert(0);
                if *count == 0 {
                    score += self.active_scores[id];
                }
                *count += 1;
            }
            if right >= window_span
                && let Some(id) = slice_ids[right - window_span]
                && let Some(count) = counts.get_mut(&id)
            {
                *count -= 1;
                if *count == 0 {
                    counts.remove(&id);
                    score -= self.active_scores[id];
                }
            }
            if right + 1 >= window_span && score > best.score {
                best.score = score;
                best.position = right + 1 - window_span;
            }
        }
        best
    }

    // Trim edges that carry no active slice and return the byte range of what remains.
    fn trimmed_block(&self, candidate: Candidate) -> Option<Range<usize>> {
        let start = candidate.position;
        let end = start + self.window_span(candidate.file_index);
        let window = &self.files[candidate.file_index][start..end];
        let is_active = |id: &SliceId| id.is_some_and(|id| self.active_scores[id] > 0);
        let first = window.iter().position(is_active)?;
        let last = window.iter().rposition(is_active)?;
        Some(start + first..start + last + self.slice_length)
    }

    // Claim the unclaimed bytes of a block, up to budget, and return how many were added.
    fn select(&mut self, candidate: Candidate, budget: usize) -> usize {
        let selected = &self.selected[candidate.file_index];
        let residuals = self
            .trimmed_block(candidate)
            .map_or_else(Vec::new, |block| subtract_ranges(block, selected));

        let mut remaining = budget;
        for residual in residuals {
            let length = residual.len().min(remaining);
            add_range(
                &mut self.selected[candidate.file_index],
                residual.start..residual.start + length,
            );
            remaining -= length;
        }

        let end = candidate.position + self.window_span(candidate.file_index);
        let window = candidate.position..end;
        for id in self.files[candidate.file_index][window].iter().flatten() {
            self.active_scores[*id] = 0;
        }
        self.generation += 1;
        budget - remaining
    }
}

// Greedily pick high-value blocks until size bytes are claimed; returns the ranges per file.
pub fn select_ranges(
    index: SliceIndex,
    size: usize,
    slice_length: usize,
    block_length: usize,
    verbose: bool,
) -> Vec<Vec<Range<usize>>> {
    let mut selector = Selector {
        selected: vec![Vec::new(); index.files.len()],
        files: index.files,
        active_scores: index.scores,
        slice_length,
        window_span: block_length - slice_length + 1,
        generation: 0,
    };
    let mut heap = (0..selector.files.len())
        .map(|file_index| selector.best_candidate(file_index))
        .collect::<BinaryHeap<_>>();

    let mut selected_bytes = 0;
    let mut selected_blocks = 0;
    while selected_bytes < size
        && let Some(candidate) = heap.pop()
    {
        if candidate.score == 0 {
            break;
        }
        // Scores only ever decrease, so a stale entry is an upper bound: rescore it when it surfaces.
        if candidate.generation == selector.generation {
            selected_bytes += selector.select(candidate, size - selected_bytes);
            selected_blocks += 1;
            if verbose {
                let mut stderr = std::io::stderr().lock();
                let _ = write!(
                    stderr,
                    "\r  selected {selected_blocks} blocks ({selected_bytes}/{size} bytes)"
                );
                let _ = stderr.flush();
            }
        }
        heap.push(selector.best_candidate(candidate.file_index));
    }
    selector.selected
}
