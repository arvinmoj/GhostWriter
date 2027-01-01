//! A one-thread HTTP server for tests, so that no test calls a real provider.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

/// Answers every request with `status` and `body`. Returns its base URL.
pub(crate) fn serve(status: u16, body: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let response = format!(
        "HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let (mut line, mut length) = (String::new(), 0);
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            // Read the request body, or closing would reset the connection.
            let _ = reader.read_exact(&mut vec![0; length]);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    url
}
