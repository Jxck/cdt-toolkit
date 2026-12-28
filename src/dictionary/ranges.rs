use std::ops::Range;

// Insert a byte range into a sorted, disjoint set of ranges, merging anything it touches.
pub fn add_range(ranges: &mut Vec<Range<usize>>, new: Range<usize>) {
    if new.is_empty() {
        return;
    }
    // Everything in first..last overlaps or is adjacent to the new range.
    let first = ranges.partition_point(|range| range.end < new.start);
    let last = ranges.partition_point(|range| range.start <= new.end);
    let mut merged = new;
    if first < last {
        merged.start = merged.start.min(ranges[first].start);
        merged.end = merged.end.max(ranges[last - 1].end);
    }
    ranges.splice(first..last, [merged]);
}

// Return the parts of target not covered by a sorted, disjoint set of ranges.
pub fn subtract_ranges(target: Range<usize>, ranges: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut cursor = target.start;
    let mut residuals = Vec::new();
    for range in ranges {
        if range.start >= target.end {
            break;
        }
        if range.start > cursor {
            residuals.push(cursor..range.start);
        }
        cursor = cursor.max(range.end);
    }
    if cursor < target.end {
        residuals.push(cursor..target.end);
    }
    residuals
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    #[test]
    fn add_range_keeps_disjoint_ranges_sorted() {
        let mut ranges = vec![10..20];
        add_range(&mut ranges, 30..40);
        add_range(&mut ranges, 0..5);
        assert_eq!(ranges, [0..5, 10..20, 30..40]);
    }

    #[test]
    fn add_range_merges_overlapping_and_adjacent_ranges() {
        let mut ranges = vec![0..5, 10..20, 30..40, 50..60];
        add_range(&mut ranges, 20..30);
        assert_eq!(ranges, [0..5, 10..40, 50..60]);
        add_range(&mut ranges, 3..55);
        assert_eq!(ranges, [0..60]);
        add_range(&mut ranges, 10..20);
        assert_eq!(ranges, [0..60]);
    }

    #[test]
    fn add_range_ignores_empty_ranges() {
        let mut ranges = vec![0..5];
        add_range(&mut ranges, 7..7);
        assert_eq!(ranges, [0..5]);
    }

    #[test]
    fn subtract_ranges_returns_only_uncovered_parts() {
        let covered = [0..5, 10..20, 30..40];
        assert_eq!(subtract_ranges(5..10, &covered), [5..10]);
        assert_eq!(subtract_ranges(3..35, &covered), [5..10, 20..30]);
        assert_eq!(subtract_ranges(15..50, &covered), [20..30, 40..50]);
        assert!(subtract_ranges(12..18, &covered).is_empty());
        assert_eq!(subtract_ranges(1..4, &[]), [1..4]);
    }
}
