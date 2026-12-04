use axum::{body::Body, http::header, response::Response};
use ersatzrs_core::hls::HlsJukeboxReceipt;
use futures_util::{stream, StreamExt};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Attribute only bytes actually polled from this public response. A dropped
/// body or read error cannot acknowledge delivery of a complete segment.
pub(super) fn observe(response: Response, receipt: Arc<dyn HlsJukeboxReceipt>) -> Response {
    let (mut parts, body) = response.into_parts();
    parts.headers.remove(header::CONTENT_LENGTH);
    let initial = (body.into_data_stream(), Some(Sha256::new()), receipt);
    let observed = stream::unfold(initial, |(mut input, mut digest, receipt)| async move {
        if let Some(chunk) = input.next().await {
            if let Ok(bytes) = &chunk {
                if let Some(digest) = &mut digest {
                    digest.update(bytes);
                }
            } else {
                digest = None;
            }
            Some((chunk, (input, digest, receipt)))
        } else {
            if let Some(digest) = digest {
                receipt.delivered(digest.finalize().into()).await;
            }
            None
        }
    });
    Response::from_parts(parts, Body::from_stream(observed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Receipt(Mutex<Vec<[u8; 32]>>);

    #[async_trait::async_trait]
    impl HlsJukeboxReceipt for Receipt {
        async fn delivered(&self, digest: [u8; 32]) {
            self.0.lock().unwrap().push(digest);
        }
    }

    #[tokio::test]
    async fn jukebox_segment_receipt_requires_response_eof() {
        let receipt = Arc::new(Receipt::default());
        let response = || observe("segment bytes".into_response(), receipt.clone());
        drop(response());
        let mut partial = response().into_body().into_data_stream();
        assert!(partial.next().await.unwrap().is_ok());
        drop(partial);
        assert!(receipt.0.lock().unwrap().is_empty());
        assert_eq!(
            axum::body::to_bytes(response().into_body(), 32)
                .await
                .unwrap(),
            "segment bytes"
        );
        let expected: [u8; 32] = Sha256::digest(b"segment bytes").into();
        assert_eq!(*receipt.0.lock().unwrap(), vec![expected]);
    }
}
