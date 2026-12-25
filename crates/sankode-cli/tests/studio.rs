//! `sankode studio` must work for someone who has only the `sankode` program.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn studio_starts_outside_the_source_folder_without_cargo() {
    let mut studio = Running(
        Command::new(env!("CARGO_BIN_EXE_sankode"))
            .args(["studio", "--port", "0", "--no-open"])
            .current_dir(std::env::temp_dir())
            .env("PATH", "")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );

    // Studio prints the address it is listening on, and then a little more, so
    // its output must stay open until the end.
    let mut output = BufReader::new(studio.0.stdout.take().unwrap()).lines();
    let address = output
        .find_map(|line| line.unwrap().split_once("http://").map(|(_, rest)| rest.trim().to_string()))
        .expect("Studio should print its address");

    let mut client = TcpStream::connect(&address).unwrap();
    write!(client, "GET / HTTP/1.1\r\nHost: {}\r\n\r\n", address).unwrap();
    let mut response = String::new();
    client.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200"), "{}", response);
}
