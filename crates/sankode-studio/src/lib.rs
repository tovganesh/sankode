//! Sankode Studio: a small browser-based editor, served on this computer only.

mod html;

use colored::Colorize;
use html::STUDIO_HTML;
use sankode_borrowck::check_ownership;
use sankode_eval::Interpreter;
use sankode_ime::Transliterator;
use sankode_lexer::Lexer;
use sankode_parser::Parser;
use sankode_semantics::TypeChecker;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

#[derive(Deserialize)]
struct RunRequest {
    code: String,
    mode: Option<String>,
}

#[derive(Serialize)]
struct RunResponse {
    success: bool,
    output: String,
    error: Option<String>,
    tokens: String,
    ast: String,
}

#[derive(Deserialize)]
struct CheckRequest {
    code: String,
}

#[derive(Serialize)]
struct CheckResponse {
    valid: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
struct TransliterateRequest {
    text: String,
}

#[derive(Serialize)]
struct TransliterateResponse {
    devanagari: String,
}

/// Serves Studio on `port` (0 picks a free one) until the process is stopped.
/// Returns only if the port cannot be used.
pub fn serve(port: u16, open_in_browser: bool) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let addr = listener.local_addr()?;

    println!("{}", "=========================================================".cyan());
    println!("{}", "  ॥ सङ्कोड वेधशाला ॥ (Sankode Studio v०.१.०)".yellow().bold());
    println!("  Minimal Devanagari IDE for Sankode & Sanskript");
    println!("  सङ्केतवेधशाला अत्र उपलब्धा अस्ति:");
    println!("  {}", format!("http://{}", addr).green().bold());
    println!("  विरामार्थं Ctrl+C नुदन्तु। (Press Ctrl+C to stop)");
    println!("{}", "=========================================================".cyan());

    if open_in_browser {
        open_browser(&format!("http://{}", addr));
    }

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                std::thread::spawn(move || {
                    handle_client(stream);
                });
            }
            Err(e) => eprintln!("Connection error: {}", e),
        }
    }
    Ok(())
}

const MAX_PAYLOAD_SIZE: usize = 1024 * 1024; // 1 MB limit

fn handle_client(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(5)));

    let mut buffer = Vec::new();
    let mut chunk = [0; 4096];
    let mut content_length = 0;
    let mut header_end = None;

    loop {
        let n = match stream.read(&mut chunk) {
            Ok(n) if n > 0 => n,
            _ => break,
        };
        buffer.extend_from_slice(&chunk[..n]);

        if buffer.len() > MAX_PAYLOAD_SIZE {
            let too_large = "HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\n\r\n";
            let _ = stream.write_all(too_large.as_bytes());
            return;
        }

        if header_end.is_none() {
            if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let header_str = String::from_utf8_lossy(&buffer[..pos]);
                for line in header_str.lines() {
                    let lower = line.to_lowercase();
                    if lower.starts_with("content-length:") {
                        let parts: Vec<&str> = line.split(':').collect();
                        if parts.len() >= 2 {
                            content_length = parts[1].trim().parse().unwrap_or(0);
                        }
                    }
                }
                if content_length > MAX_PAYLOAD_SIZE {
                    let too_large = "HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\n\r\n";
                    let _ = stream.write_all(too_large.as_bytes());
                    return;
                }
            }
        }

        if let Some(hdr_len) = header_end {
            if buffer.len() >= hdr_len + content_length {
                break;
            }
        }
    }

    let hdr_len = match header_end {
        Some(len) => len,
        None => return,
    };

    let header_str = String::from_utf8_lossy(&buffer[..hdr_len]);
    let mut lines = header_str.lines();
    let request_line = match lines.next() {
        Some(l) => l,
        None => return,
    };

    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }

    let method = parts[0];
    let path = parts[1];

    let port = stream.local_addr().map(|a| a.port()).unwrap_or(0);
    if let Err((status, reason)) = authorize_request(method, &header_str, port) {
        send_json(&mut stream, status, &serde_json::json!({ "error": reason }));
        return;
    }

    if method == "GET" && (path == "/" || path == "/index.html") {
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
            STUDIO_HTML.len(),
            STUDIO_HTML
        );
        let _ = stream.write_all(response.as_bytes());
        return;
    }

    let body = String::from_utf8_lossy(&buffer[hdr_len..hdr_len + content_length]);

    match (method, path) {
        ("POST", "/api/run") => {
            let req: RunRequest = match serde_json::from_str(&body) {
                Ok(r) => r,
                Err(e) => {
                    send_json(&mut stream, 400, &serde_json::json!({ "error": e.to_string() }));
                    return;
                }
            };
            let mode = req.mode.as_deref().unwrap_or("sankode");
            let resp = execute_code_for_studio(&req.code, mode);
            send_json(&mut stream, 200, &resp);
        }
        ("POST", "/api/check") => {
            let req: CheckRequest = match serde_json::from_str(&body) {
                Ok(r) => r,
                Err(e) => {
                    send_json(&mut stream, 400, &serde_json::json!({ "error": e.to_string() }));
                    return;
                }
            };
            let resp = check_code_for_studio(&req.code);
            send_json(&mut stream, 200, &resp);
        }
        ("POST", "/api/transliterate") => {
            let req: TransliterateRequest = match serde_json::from_str(&body) {
                Ok(r) => r,
                Err(e) => {
                    send_json(&mut stream, 400, &serde_json::json!({ "error": e.to_string() }));
                    return;
                }
            };
            let dev = Transliterator::to_devanagari(&req.text);
            send_json(&mut stream, 200, &TransliterateResponse { devanagari: dev });
        }
        _ => {
            let not_found = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
            let _ = stream.write_all(not_found.as_bytes());
        }
    }
}

/// Accepts a request only if it comes from the Studio page itself.
///
/// `/api/run` executes programs that can read and write files, so any website
/// open in the user's browser must be kept away from it:
/// - `Host` must be this loopback server (stops DNS rebinding);
/// - `Origin`, which browsers attach to every cross-site POST, must match it;
/// - a POST must be JSON, which no site can send here without a CORS preflight,
///   and Studio never answers a preflight.
fn authorize_request(method: &str, headers: &str, port: u16) -> Result<(), (u16, &'static str)> {
    let header = |name: &str| {
        headers.lines().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
        })
    };

    let host = header("host").unwrap_or("").to_ascii_lowercase();
    let is_studio = ["127.0.0.1", "localhost"].iter().any(|name| {
        // Browsers leave the default port out of `Host`.
        host == format!("{}:{}", name, port) || (port == 80 && host == *name)
    });
    if !is_studio {
        return Err((403, "Host is not this Studio server"));
    }
    if let Some(origin) = header("origin") {
        if !origin.eq_ignore_ascii_case(&format!("http://{}", host)) {
            return Err((403, "Cross-origin requests are not allowed"));
        }
    }
    if method == "POST" {
        let media_type = header("content-type").unwrap_or("").split(';').next().unwrap_or("").trim();
        if !media_type.eq_ignore_ascii_case("application/json") {
            return Err((415, "Content-Type must be application/json"));
        }
    }
    Ok(())
}

fn send_json<T: Serialize>(stream: &mut TcpStream, status: u16, data: &T) {
    let json = serde_json::to_string(data).unwrap_or_default();
    let status_line = match status {
        200 => "200 OK",
        400 => "400 Bad Request",
        403 => "403 Forbidden",
        415 => "415 Unsupported Media Type",
        _ => "500 Internal Server Error",
    };
    let response = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
        status_line,
        json.len(),
        json
    );
    let _ = stream.write_all(response.as_bytes());
}

fn execute_code_for_studio(code: &str, mode: &str) -> RunResponse {
    let mut lexer = Lexer::new(code);
    let tokens = match lexer.tokenize() {
        Ok(t) => t,
        Err(e) => {
            return RunResponse {
                success: false,
                output: String::new(),
                error: Some(format!("पदच्छेदे दोषः (Lexer error): {}", e)),
                tokens: String::new(),
                ast: String::new(),
            };
        }
    };

    let tokens_debug: String = tokens
        .iter()
        .map(|t| format!("{:15} {:?} at {}\n", t.kind.to_string(), t.kind, t.span))
        .collect();

    let mut parser = Parser::new(tokens);
    let program = match parser.parse_program() {
        Ok(p) => p,
        Err(e) => {
            return RunResponse {
                success: false,
                output: String::new(),
                error: Some(format!("वाक्यरचनादोषः (Parser error): {}", e)),
                tokens: tokens_debug,
                ast: String::new(),
            };
        }
    };

    let ast_debug = format!("{:#?}", program);

    if mode == "sankode" {
        let typed = match TypeChecker::new().check(&program) {
            Ok(typed) => typed,
            Err(e) => {
                return RunResponse {
                    success: false,
                    output: String::new(),
                    error: Some(format!("प्रकारदोषः (Type error): {}", e)),
                    tokens: tokens_debug,
                    ast: ast_debug,
                };
            }
        };

        if let Err(e) = check_ownership(&typed) {
            return RunResponse {
                success: false,
                output: String::new(),
                error: Some(format!("स्वामित्वदोषः (Borrow error): {}", e)),
                tokens: tokens_debug,
                ast: ast_debug,
            };
        }
    }

    let mut interpreter = Interpreter::new();
    interpreter.max_steps = Some(500_000);
    interpreter.stdout_capture = Some(Vec::new());
    interpreter.load_program(&program);

    match interpreter.run_main() {
        Ok(_) => {
            let captured = interpreter.stdout_capture.unwrap_or_default();
            RunResponse {
                success: true,
                output: captured.join("\n"),
                error: None,
                tokens: tokens_debug,
                ast: ast_debug,
            }
        }
        Err(e) => {
            let captured = interpreter.stdout_capture.unwrap_or_default();
            RunResponse {
                success: false,
                output: captured.join("\n"),
                error: Some(format!("निष्पादने दोषः (Runtime error): {}", e)),
                tokens: tokens_debug,
                ast: ast_debug,
            }
        }
    }
}

fn check_code_for_studio(code: &str) -> CheckResponse {
    let mut lexer = Lexer::new(code);
    let tokens = match lexer.tokenize() {
        Ok(t) => t,
        Err(e) => {
            return CheckResponse {
                valid: false,
                error: Some(format!("पदच्छेदे दोषः: {}", e)),
            };
        }
    };

    let mut parser = Parser::new(tokens);
    let program = match parser.parse_program() {
        Ok(p) => p,
        Err(e) => {
            return CheckResponse {
                valid: false,
                error: Some(format!("वाक्यरचनादोषः: {}", e)),
            };
        }
    };

    let typed = match TypeChecker::new().check(&program) {
        Ok(typed) => typed,
        Err(e) => {
            return CheckResponse {
                valid: false,
                error: Some(format!("प्रकारदोषः: {}", e)),
            };
        }
    };

    if let Err(e) = check_ownership(&typed) {
        return CheckResponse {
            valid: false,
            error: Some(format!("स्वामित्वदोषः: {}", e)),
        };
    }

    CheckResponse {
        valid: true,
        error: None,
    }
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN_BODY: &str = r#"{"code":"क्रिया मुख्य() -> रिक्त\nमुद्रय(\"चलति\")।\nइति"}"#;

    /// Sends one raw request to a real Studio connection. `{port}` in `headers`
    /// is replaced by the port the server is listening on.
    fn request(method: &str, path: &str, headers: &[&str], body: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || handle_client(listener.accept().unwrap().0));

        let mut raw = format!("{} {} HTTP/1.1\r\n", method, path);
        for h in headers {
            raw.push_str(&h.replace("{port}", &port.to_string()));
            raw.push_str("\r\n");
        }
        raw.push_str(&format!("Content-Length: {}\r\n\r\n{}", body.len(), body));

        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.write_all(raw.as_bytes()).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        server.join().unwrap();
        response
    }

    #[test]
    fn studio_page_can_run_code() {
        for host in ["127.0.0.1", "localhost"] {
            let response = request(
                "POST",
                "/api/run",
                &[
                    &format!("Host: {}:{{port}}", host),
                    &format!("Origin: http://{}:{{port}}", host),
                    "Content-Type: application/json",
                ],
                RUN_BODY,
            );
            assert!(response.starts_with("HTTP/1.1 200"), "{}", response);
            assert!(response.contains("चलति"), "{}", response);
        }
    }

    #[test]
    fn runaway_recursion_is_reported() {
        let body = r#"{"code":"क्रिया अनन्तम्() -> रिक्त\nअनन्तम्()।\nइति\nक्रिया मुख्य() -> रिक्त\nअनन्तम्()।\nइति"}"#;
        let response = request("POST", "/api/run", &["Host: 127.0.0.1:{port}", "Content-Type: application/json"], body);
        assert!(response.contains("Call stack depth limit exceeded"), "{}", response);
    }

    #[test]
    fn other_sites_cannot_run_code() {
        for origin in ["https://evil.example", "http://127.0.0.1:1", "null"] {
            let response = request(
                "POST",
                "/api/run",
                &["Host: 127.0.0.1:{port}", &format!("Origin: {}", origin), "Content-Type: application/json"],
                RUN_BODY,
            );
            assert!(response.starts_with("HTTP/1.1 403"), "{}: {}", origin, response);
            assert!(!response.contains("चलति"));
        }
    }

    #[test]
    fn requests_browsers_send_without_preflight_cannot_run_code() {
        let response = request("POST", "/api/run", &["Host: 127.0.0.1:{port}", "Content-Type: text/plain"], RUN_BODY);
        assert!(response.starts_with("HTTP/1.1 415"), "{}", response);
    }

    #[test]
    fn dns_rebinding_host_is_rejected() {
        let headers = ["Host: evil.example:{port}", "Origin: http://evil.example:{port}", "Content-Type: application/json"];
        for (method, path) in [("POST", "/api/run"), ("GET", "/")] {
            let response = request(method, path, &headers, RUN_BODY);
            assert!(response.starts_with("HTTP/1.1 403"), "{}", response);
        }
    }

    #[test]
    fn responses_are_not_shared_with_other_origins() {
        let headers = ["Host: 127.0.0.1:{port}", "Content-Type: application/json"];
        for (method, path) in [("GET", "/"), ("POST", "/api/run")] {
            let response = request(method, path, &headers, RUN_BODY);
            assert!(response.starts_with("HTTP/1.1 200"), "{}", response);
            assert!(!response.to_lowercase().contains("access-control-allow-origin"));
        }
    }

    #[test]
    fn modules_cannot_be_loaded_from_the_editor() {
        // It sends one text, and must not be a way to read files.
        let code = "आयात गणितम्।\nक्रिया मुख्य() -> रिक्त\nइति";
        for error in [execute_code_for_studio(code, "sankode").error, execute_code_for_studio(code, "sanskript").error, check_code_for_studio(code).error] {
            assert!(error.is_some_and(|error| error.contains("The module cannot be loaded here")));
        }
    }
}
