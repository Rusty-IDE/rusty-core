use super::super::event_lines::EventLines;

const TEXT: &str =
    "event: one\ndata: {\"a\":\ndata: 1}\n\n: still here\r\n\r\ndata:ä\r\n\r\ndata: last";

#[test]
fn frames_are_found_however_the_bytes_are_cut() {
    for size in [1, 2, 7, 500] {
        let mut lines = EventLines::default();
        let pieces = TEXT.as_bytes().chunks(size);
        let mut frames: Vec<_> = pieces.flat_map(|piece| lines.read(piece)).collect();
        frames.extend(lines.rest());
        let data: Vec<_> = frames.iter().map(|frame| frame.data.as_str()).collect();
        assert_eq!(data, ["{\"a\":\n1}", "ä", "last"], "pieces of {size}");
        assert_eq!(frames[0].event.as_deref(), Some("one"));
        assert_eq!(frames[1].event, None);
        assert_eq!(lines.rest(), None);
    }
}
