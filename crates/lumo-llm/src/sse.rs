/// Incremental Server-Sent Events decoder yielding the payload of each `data:` line.
#[derive(Default)]
pub struct SseDecoder {
    buf: Vec<u8>,
}

impl SseDecoder {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            if let Some(data) = parse_line(&line) {
                out.push(data);
            }
        }
        out
    }

    pub fn finish(&mut self) -> Option<String> {
        let line = std::mem::take(&mut self.buf);
        parse_line(&line)
    }
}

fn parse_line(line: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(line);
    let line = line.trim_end_matches(['\r', '\n']);
    let data = line.strip_prefix("data:")?;
    Some(data.strip_prefix(' ').unwrap_or(data).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_across_chunks() {
        let mut d = SseDecoder::default();
        assert!(d.push(b"data: {\"a\"").is_empty());
        assert_eq!(
            d.push(b":1}\r\n\r\n: comment\ndata: [DONE]\n"),
            vec!["{\"a\":1}", "[DONE]"]
        );
        assert_eq!(d.finish(), None);
    }

    #[test]
    fn keeps_multibyte_chars_split_across_chunks() {
        let mut d = SseDecoder::default();
        let s = "data: é\n".as_bytes();
        assert!(d.push(&s[..7]).is_empty());
        assert_eq!(d.push(&s[7..]), vec!["é"]);
    }
}
