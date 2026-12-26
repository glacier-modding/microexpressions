use anyhow::{Context, Result, anyhow};
use studio::{Request, Studio};
use tiny_http::{Header, Method, Response, Server, StatusCode};

use crate::{GameLocation, SpeechModelLocation};

const REQUEST_PATH: &str = "/api";

pub fn run(game: &GameLocation, speech: &SpeechModelLocation, port: u16) -> Result<()> {
    let studio = Studio::open(game.directory()?, speech.model())?;
    let server = Server::http(("127.0.0.1", port))
        .map_err(|error| anyhow!("cannot listen on port {port}: {error}"))?;
    println!("answering requests at http://127.0.0.1:{port}{REQUEST_PATH}");

    for mut http_request in server.incoming_requests() {
        let response = match answer(&studio, &mut http_request) {
            Ok(packet) => {
                Response::from_data(packet).with_header(content_type("application/octet-stream"))
            }
            Err(error) => Response::from_data(format!("{error:#}"))
                .with_status_code(StatusCode(400))
                .with_header(content_type("text/plain; charset=utf-8")),
        };
        if let Err(error) = http_request.respond(response) {
            eprintln!("could not send a response: {error}");
        }
    }
    Ok(())
}

fn answer(studio: &Studio, http_request: &mut tiny_http::Request) -> Result<Vec<u8>> {
    if (http_request.method(), http_request.url()) != (&Method::Post, REQUEST_PATH) {
        return Err(anyhow!("requests are sent with POST to {REQUEST_PATH}"));
    }
    let mut body = String::new();
    http_request.as_reader().read_to_string(&mut body)?;
    let request: Request =
        serde_json::from_str(&body).context("not a request this server understands")?;
    Ok(studio.answer(request)?.to_bytes())
}

fn content_type(value: &str) -> Header {
    Header::from_bytes("Content-Type", value).expect("content types are plain ASCII")
}
