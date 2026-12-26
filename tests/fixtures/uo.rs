use serde_json::Value;

pub fn hex(text: &str) -> Vec<u8> {
    let mut bytes = vec![];
    for token in text.split_ascii_whitespace() {
        if let Some(len) = token.strip_prefix('*') {
            bytes.resize(bytes.len() + len.parse::<usize>().unwrap(), 0);
        } else {
            assert!(token.len().is_multiple_of(2), "{token}");
            for i in (0..token.len()).step_by(2) {
                bytes.push(u8::from_str_radix(&token[i..i + 2], 16).unwrap());
            }
        }
    }
    bytes
}

pub struct ServerFrame {
    pub class: &'static str,
    pub raw: Vec<u8>,
    pub compressed: Vec<u8>,
    pub path: &'static str,
    pub expected: Value,
}

pub fn server_frames() -> impl Iterator<Item = ServerFrame> {
    include_str!("uo_servuo.txt")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut columns = line.splitn(5, ' ');
            ServerFrame {
                class: columns.next().unwrap(),
                raw: hex(columns.next().unwrap()),
                compressed: hex(columns.next().unwrap()),
                path: columns.next().unwrap(),
                expected: serde_json::from_str(columns.next().unwrap()).unwrap(),
            }
        })
}
