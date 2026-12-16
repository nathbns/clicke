//! HTTP requests through `NSURLSession` (Swift's `URLSession.shared.data(for:)`), for the
//! templates' director: Ollama on this Mac and the Claude API. Blocking: call from a worker
//! thread. An ephemeral session: no cookies, no cache, nothing written to disk. Bodies and
//! headers (an API key) are never logged.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL, NSURLResponse, NSURLSession, NSURLSessionConfiguration};

/// A request: a method, a URL, headers and a body.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
}

/// What the server answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: i64,
    pub body: Vec<u8>,
}

/// The request didn't get an answer: no server, no connection, a timeout, a bad URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportError(pub String);

/// Sends `request` and waits for its answer (at most its timeout, plus a margin).
pub fn send(request: &Request) -> Result<Response, TransportError> {
    let url = NSURL::URLWithString(&NSString::from_str(&request.url)).ok_or_else(|| TransportError("bad URL".into()))?;
    let ns_request = NSMutableURLRequest::requestWithURL(&url);
    ns_request.setHTTPMethod(&NSString::from_str(&request.method));
    ns_request.setTimeoutInterval(request.timeout.as_secs_f64());
    for (name, value) in &request.headers {
        ns_request.setValue_forHTTPHeaderField(Some(&NSString::from_str(value)), &NSString::from_str(name));
    }
    if let Some(body) = &request.body {
        ns_request.setHTTPBody(Some(&NSData::with_bytes(body)));
    }
    let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    configuration.setTimeoutIntervalForRequest(request.timeout.as_secs_f64());
    configuration.setTimeoutIntervalForResource(request.timeout.as_secs_f64());
    let session: Retained<NSURLSession> = NSURLSession::sessionWithConfiguration(&configuration);

    let (tx, rx) = mpsc::channel::<Result<Response, TransportError>>();
    let block = RcBlock::new(move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
        // SAFETY: URLSession passes a valid error, response and data, or nulls.
        let result = match unsafe { (error.as_ref(), response.as_ref(), data.as_ref()) } {
            (Some(error), _, _) => Err(TransportError(error.localizedDescription().to_string())),
            (None, Some(response), data) => {
                let status = response.downcast_ref::<NSHTTPURLResponse>().map_or(0, |r| r.statusCode() as i64);
                Ok(Response { status, body: data.map(|d| d.to_vec()).unwrap_or_default() })
            }
            (None, None, _) => Err(TransportError("no response".into())),
        };
        let _ = tx.send(result);
    });
    // SAFETY: the block only sends on a channel (it's Send in practice: an mpsc sender), and it
    // is reference counted for as long as the session keeps it.
    let task = unsafe { session.dataTaskWithRequest_completionHandler(&ns_request, &block) };
    task.resume();
    let answer = rx.recv_timeout(request.timeout + Duration::from_secs(5));
    session.finishTasksAndInvalidate();
    match answer {
        Ok(result) => result,
        Err(_) => {
            task.cancel();
            Err(TransportError("timed out".into()))
        }
    }
}
