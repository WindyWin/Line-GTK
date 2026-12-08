//! GIF and meme providers. Requests go straight from this computer to the
//! provider with the user's own key. Nothing here is logged: KLIPY carries the
//! key in the URL path, so request errors are reduced to [`Error`].

use reqwest::Url;
use serde_json::Value;
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

pub const PER_PAGE: u32 = 24;
const API_LIMIT: u64 = 4 * 1024 * 1024;
const MEDIA_LIMIT: u64 = 10 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Klipy,
    Giphy,
}

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Self::Klipy => "klipy",
            Self::Giphy => "giphy",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Klipy => "KLIPY",
            Self::Giphy => "GIPHY",
        }
    }

    /// Where the user creates their own key.
    pub fn key_page(self) -> &'static str {
        match self {
            Self::Klipy => "https://partner.klipy.com/api-keys",
            Self::Giphy => "https://developers.giphy.com/dashboard/?create=true",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gif,
    /// Still images; only offered for KLIPY.
    Meme,
    /// Transparent animations; only offered for GIPHY.
    Sticker,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub preview: String,
    pub media: String,
}

#[derive(Debug)]
pub struct Page {
    pub items: Vec<Item>,
    pub has_next: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Key,
    RateLimited,
    Network,
    TooLarge,
    Invalid,
}

/// One page of trending results, or search results when `query` is not empty.
/// Pages start at 1. Blocking.
pub fn browse(
    provider: Provider,
    kind: Kind,
    key: &str,
    query: &str,
    page: u32,
) -> Result<Page, Error> {
    let url = api_url(provider, kind, key, query, page)?;
    // KLIPY answers 404 for an unknown key.
    let body = get(url, API_LIMIT, Error::Key)?;
    let root: Value = serde_json::from_slice(&body).map_err(|_| Error::Invalid)?;
    parse(provider, kind, &root)
}

/// Downloads a preview or the file to send, with the extension its content
/// really has. Blocking.
pub fn download(url: &str) -> Result<(Vec<u8>, &'static str), Error> {
    let url = Url::parse(url).map_err(|_| Error::Invalid)?;
    if !allowed(&url) {
        return Err(Error::Invalid);
    }
    let bytes = get(url, MEDIA_LIMIT, Error::Invalid)?;
    let extension = extension(&bytes).ok_or(Error::Invalid)?;
    Ok((bytes, extension))
}

fn extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.starts_with(b"\x89PNG") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else {
        None
    }
}

/// HTTPS on a provider's own domain, for the first request and every redirect.
fn allowed(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            host == "static.klipy.co"
                || ["klipy.com", "giphy.com"].iter().any(|domain| {
                    host == *domain
                        || host
                            .strip_suffix(domain)
                            .is_some_and(|prefix| prefix.ends_with('.'))
                })
        })
}

fn client() -> Result<&'static reqwest::blocking::Client, Error> {
    static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let redirects = reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 3 || !allowed(attempt.url()) {
                    attempt.error("redirect not allowed")
                } else {
                    attempt.follow()
                }
            });
            reqwest::blocking::Client::builder()
                .user_agent("Line-GTK")
                .timeout(Duration::from_secs(20))
                .referer(false)
                .redirect(redirects)
                .build()
                .ok()
        })
        .as_ref()
        .ok_or(Error::Network)
}

fn get(url: Url, limit: u64, not_found: Error) -> Result<Vec<u8>, Error> {
    let response = client()?.get(url).send().map_err(|_| Error::Network)?;
    match response.status().as_u16() {
        200..=299 => {}
        401 | 403 => return Err(Error::Key),
        404 => return Err(not_found),
        429 => return Err(Error::RateLimited),
        _ => return Err(Error::Network),
    }
    if response.content_length().is_some_and(|size| size > limit) {
        return Err(Error::TooLarge);
    }
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Network)?;
    if bytes.len() as u64 > limit {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

fn api_url(
    provider: Provider,
    kind: Kind,
    key: &str,
    query: &str,
    page: u32,
) -> Result<Url, Error> {
    // GIPHY rejects longer search terms.
    let query: String = query.trim().chars().take(50).collect();
    let action = if query.is_empty() {
        "trending"
    } else {
        "search"
    };
    let page = page.max(1);
    let mut url = match provider {
        Provider::Klipy => {
            let collection = match kind {
                Kind::Gif => "gifs",
                Kind::Meme => "static-memes",
                Kind::Sticker => "stickers",
            };
            let mut url = Url::parse("https://api.klipy.com/api/v1").map_err(|_| Error::Invalid)?;
            url.path_segments_mut()
                .map_err(|_| Error::Invalid)?
                .extend([key, collection, action]);
            url.query_pairs_mut()
                .append_pair("page", &page.to_string())
                .append_pair("per_page", &PER_PAGE.to_string())
                .append_pair("content_filter", "medium");
            url
        }
        Provider::Giphy => {
            let collection = if kind == Kind::Sticker {
                "stickers"
            } else {
                "gifs"
            };
            let mut url = Url::parse("https://api.giphy.com/v1").map_err(|_| Error::Invalid)?;
            url.path_segments_mut()
                .map_err(|_| Error::Invalid)?
                .extend([collection, action]);
            url.query_pairs_mut()
                .append_pair("api_key", key)
                .append_pair("limit", &PER_PAGE.to_string())
                .append_pair("offset", &((page - 1) * PER_PAGE).to_string())
                .append_pair("rating", "pg-13");
            url
        }
    };
    if !query.is_empty() {
        url.query_pairs_mut().append_pair("q", &query);
    }
    Ok(url)
}

/// The first rendition that is on an allowed host and not known to be too big.
fn pick<'a>(renditions: impl IntoIterator<Item = &'a Value>) -> Option<String> {
    renditions.into_iter().find_map(|rendition| {
        // KLIPY sends sizes as numbers, GIPHY as strings.
        let size = &rendition["size"];
        let size = size
            .as_u64()
            .or_else(|| size.as_str().and_then(|text| text.parse().ok()));
        let url = rendition["url"].as_str()?;
        (size.unwrap_or(0) <= MEDIA_LIMIT && Url::parse(url).is_ok_and(|url| allowed(&url)))
            .then(|| url.to_string())
    })
}

/// Keeps the provider's order, as both providers require.
fn parse(provider: Provider, kind: Kind, root: &Value) -> Result<Page, Error> {
    let list = match provider {
        Provider::Klipy => &root["data"]["data"],
        Provider::Giphy => &root["data"],
    };
    let list = list.as_array().ok_or(Error::Invalid)?;
    let items = list
        .iter()
        .filter_map(|entry| {
            let (preview, media) = match (provider, kind) {
                (Provider::Klipy, Kind::Gif | Kind::Sticker) => {
                    let file = &entry["file"];
                    (
                        pick([&file["sm"]["gif"], &file["xs"]["gif"], &file["md"]["gif"]]),
                        pick([&file["md"]["gif"], &file["hd"]["gif"], &file["sm"]["gif"]]),
                    )
                }
                (Provider::Klipy, Kind::Meme) => {
                    let file = &entry["file"];
                    (
                        pick([&file["sm"]["png"], &file["sm"]["jpg"], &file["md"]["png"]]),
                        pick([
                            &file["hd"]["png"],
                            &file["hd"]["jpg"],
                            &file["md"]["png"],
                            &file["md"]["jpg"],
                        ]),
                    )
                }
                (Provider::Giphy, _) => {
                    let images = &entry["images"];
                    (
                        pick([
                            &images["fixed_height_small"],
                            &images["fixed_height"],
                            &images["preview_gif"],
                        ]),
                        pick([
                            &images["downsized_large"],
                            &images["downsized"],
                            &images["original"],
                        ]),
                    )
                }
            };
            Some(Item {
                title: entry["title"].as_str().unwrap_or("").to_string(),
                preview: preview?,
                media: media?,
            })
        })
        .collect();
    let has_next = match provider {
        Provider::Klipy => root["data"]["has_next"]
            .as_bool()
            .unwrap_or(list.len() >= PER_PAGE as usize),
        Provider::Giphy => {
            let pagination = &root["pagination"];
            let seen = pagination["offset"].as_u64().unwrap_or(0) + list.len() as u64;
            !list.is_empty() && pagination["total_count"].as_u64().unwrap_or(0) > seen
        }
    };
    Ok(Page { items, has_next })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn klipy_results_keep_order_and_skip_unusable_entries() {
        let rendition = |name: &str, size: u64| json!({"url": format!("https://static.klipy.com/{name}.gif"), "size": size});
        let root = json!({"result": true, "data": {"has_next": true, "data": [
            {"title": "first", "file": {
                "sm": {"gif": rendition("a-sm", 1)},
                "md": {"gif": rendition("a-md", MEDIA_LIMIT + 1)},
                "hd": {"gif": rendition("a-hd", 5)},
            }},
            {"title": "advert", "content": "<html>"},
            {"title": "second", "file": {"sm": {"gif": rendition("b-sm", 1)}}},
        ]}});
        let page = parse(Provider::Klipy, Kind::Gif, &root).unwrap();
        assert!(page.has_next);
        assert_eq!(
            page.items.iter().map(|i| &*i.title).collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(page.items[0].media, "https://static.klipy.com/a-hd.gif");
    }

    #[test]
    fn klipy_memes_send_the_large_still_image() {
        let root = json!({"data": {"data": [{"title": "m", "file": {
            "sm": {"png": {"url": "https://static.klipy.com/s.png"}},
            "hd": {"png": {"url": "https://static.klipy.com/h.png"}},
        }}]}});
        let page = parse(Provider::Klipy, Kind::Meme, &root).unwrap();
        assert!(!page.has_next);
        assert_eq!(page.items[0].preview, "https://static.klipy.com/s.png");
        assert_eq!(page.items[0].media, "https://static.klipy.com/h.png");
    }

    #[test]
    fn giphy_results_read_string_sizes_and_pagination() {
        let root = json!({
            "data": [{"title": "g", "images": {
                "fixed_height_small": {"url": "https://media1.giphy.com/s.gif", "size": "10"},
                "downsized_large": {"url": "https://media1.giphy.com/big.gif", "size": "99999999"},
                "downsized": {"url": "https://media1.giphy.com/d.gif", "size": "20"},
            }}],
            "pagination": {"offset": 0, "total_count": 100},
        });
        let page = parse(Provider::Giphy, Kind::Gif, &root).unwrap();
        assert!(page.has_next);
        assert_eq!(page.items[0].media, "https://media1.giphy.com/d.gif");
        assert_eq!(
            parse(Provider::Giphy, Kind::Gif, &json!({})).unwrap_err(),
            Error::Invalid
        );
    }

    #[test]
    fn only_https_provider_hosts_are_fetched() {
        for url in [
            "https://api.klipy.com/x",
            "https://static2.klipy.com/x",
            "https://static.klipy.co/x",
            "https://media.giphy.com/x",
        ] {
            assert!(allowed(&Url::parse(url).unwrap()), "{url}");
        }
        for url in [
            "http://media.giphy.com/x",
            "https://evilgiphy.com/x",
            "https://giphy.com.example.org/x",
            "https://user@media.giphy.com/x",
            "https://media.giphy.com:8443/x",
            "https://127.0.0.1/x",
        ] {
            assert!(!allowed(&Url::parse(url).unwrap()), "{url}");
        }
        assert_eq!(download("https://example.org/a.gif"), Err(Error::Invalid));
    }

    #[test]
    fn request_urls_encode_the_search_text() {
        let url = api_url(Provider::Klipy, Kind::Meme, "KEY", " mèo & chó ", 2).unwrap();
        assert_eq!(url.path(), "/api/v1/KEY/static-memes/search");
        assert!(url.query().unwrap().contains("page=2"));
        assert_eq!(
            url.query_pairs().find(|(k, _)| k == "q").unwrap().1,
            "mèo & chó"
        );
        let url = api_url(Provider::Giphy, Kind::Gif, "KEY", "", 3).unwrap();
        assert_eq!(url.path(), "/v1/gifs/trending");
        assert!(url.query().unwrap().contains("offset=48"));
        assert!(!url.query().unwrap().contains("q="));
        let url = api_url(Provider::Giphy, Kind::Sticker, "KEY", "hi", 1).unwrap();
        assert_eq!(url.path(), "/v1/stickers/search");
    }

    #[test]
    fn media_type_comes_from_the_content() {
        assert_eq!(extension(b"GIF89a..."), Some("gif"));
        assert_eq!(extension(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(extension(&[0xff, 0xd8, 0xff, 0xe0]), Some("jpg"));
        assert_eq!(extension(b"<!doctype html>"), None);
    }
}
