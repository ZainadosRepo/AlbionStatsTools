//! Download of the full catalogue, started only by the player.
//!
//! It follows `master` and not a fixed revision: item and spell numbers move with each game
//! patch, so an older revision would put wrong names on what the capture reads.

use albion_core::catalog::Catalog;
use core::time::Duration;
use reqwest::{redirect, Client, StatusCode};

const SOURCE: &str = "https://raw.githubusercontent.com/ao-data/ao-bin-dumps/master";
const MIB: usize = 1 << 20;

/// The four files, as text.
pub struct Dumps {
    items_json: String,
    world_json: String,
    spells_xml: String,
    items_xml: String,
}

/// Downloads every file, or none. `received` is called with the size of each piece.
pub async fn download(received: impl Fn(usize)) -> Result<Dumps, String> {
    let client = client()?;
    let file = |name: &'static str, cap: usize| {
        let (client, received) = (&client, &received);
        async move {
            fetch(client, &format!("{SOURCE}/{name}"), cap, received)
                .await
                .map_err(|e| format!("{name} : {e}"))
        }
    };
    // Each cap is at least twice the size of the file when this was written.
    Ok(Dumps {
        items_json: file("formatted/items.json", 64 * MIB).await?,
        world_json: file("formatted/world.json", MIB).await?,
        spells_xml: file("spells.xml", 32 * MIB).await?,
        items_xml: file("items.xml", 32 * MIB).await?,
    })
}

/// Adds the files to `catalog`. A file that does not parse refuses them all.
pub fn merge(mut catalog: Catalog, dumps: &Dumps) -> Result<Catalog, String> {
    catalog.merge_ao_bin_dumps_items(&dumps.items_json)?;
    catalog.merge_ao_bin_dumps_world(&dumps.world_json)?;
    catalog.merge_ao_bin_dumps_spells_xml(&dumps.spells_xml)?;
    catalog.merge_ao_bin_dumps_items_xml(&dumps.items_xml)?;
    Ok(catalog)
}

fn client() -> Result<Client, String> {
    // Fails when the updater already did it. Without one, building the client panics.
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .https_only(true)
        .redirect(redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        // Between two pieces: a slow line is fine, a dead one is not.
        .read_timeout(Duration::from_secs(30))
        // For one file, so that a trickle cannot keep the button busy for ever.
        .timeout(Duration::from_secs(15 * 60))
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch(
    client: &Client,
    url: &str,
    cap: usize,
    received: impl Fn(usize),
) -> Result<String, String> {
    let failed = |e: reqwest::Error| format!("connexion interrompue ({})", e.without_url());
    let mut response = client.get(url).send().await.map_err(failed)?;
    if response.status() != StatusCode::OK {
        return Err(format!("réponse {}", response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(piece) = response.chunk().await.map_err(failed)? {
        if body.len() + piece.len() > cap {
            return Err(format!("plus de {} Mo, refusé", cap / MIB));
        }
        body.extend_from_slice(&piece);
        received(piece.len());
    }
    String::from_utf8(body).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Answers one request with `reply`, then closes.
    fn serve(reply: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 1024]);
            let _ = stream.write_all(reply.as_bytes());
        });
        url
    }

    fn get(reply: &str, cap: usize) -> (Result<String, String>, usize) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder().no_proxy().build().unwrap();
        let url = serve(reply.into());
        let received = Cell::new(0);
        let body = tauri::async_runtime::block_on(fetch(&client, &url, cap, |n| {
            received.set(received.get() + n)
        }));
        (body, received.get())
    }

    #[test]
    fn a_file_is_read_whole_and_counted() {
        let reply = "HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello";
        assert_eq!(get(reply, 5), (Ok("hello".into()), 5));
    }

    #[test]
    fn a_file_over_its_cap_is_refused_even_without_an_announced_size() {
        let reply = "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\nhello";
        assert!(get(reply, 4).0.is_err());
    }

    #[test]
    fn a_cut_or_an_error_answer_is_refused() {
        let cut = "HTTP/1.1 200 OK\r\ncontent-length: 50\r\n\r\nhello";
        assert!(get(cut, 100).0.is_err());
        let missing = "HTTP/1.1 404 Not Found\r\ncontent-length: 5\r\n\r\nhello";
        assert_eq!(get(missing, 100).0, Err("réponse 404".into()));
    }

    #[test]
    fn one_unreadable_file_refuses_them_all() {
        let base = Catalog::from_json_str(crate::CATALOG_JSON).unwrap();
        let dumps = Dumps {
            items_json: r#"[{"Index":"999","UniqueName":"T4_TEST"}]"#.into(),
            world_json: "[]".into(),
            spells_xml: "<html>".into(),
            items_xml: "<items></items>".into(),
        };
        assert!(merge(base.clone(), &dumps).is_err());
        let dumps = Dumps {
            spells_xml: "<spells></spells>".into(),
            ..dumps
        };
        let merged = merge(base.clone(), &dumps).unwrap();
        assert_eq!(merged.item_count(), base.item_count() + 1);
    }
}
