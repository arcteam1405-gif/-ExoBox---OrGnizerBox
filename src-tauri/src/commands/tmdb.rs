//! کلاینت امن TMDB در سمت Rust.
//!
//! کلید فقط در Rust خوانده می‌شود (متغیر محیطی `TMDB_API_KEY` یا `settings.json` در
//! `app_data_dir`) و درخواست‌های شبکه بدون مواجهه با CORS و بدون افشای کلید در
//! فرانت‌اند انجام می‌شوند.

use serde_json::{json, Value};

use crate::commands::settings::env_tmdb_key;
use crate::state::AppState;

const TMDB_BASE: &str = "https://api.themoviedb.org/3";
const IMAGE_BASE: &str = "https://image.tmdb.org/t/p";

static NULL_VALUE: Value = Value::Null;

fn null() -> &'static Value {
    &NULL_VALUE
}

fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(null())
}

fn arr<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.as_slice())
        .unwrap_or(&[])
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn number(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_i64)
}

fn float(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn first_non_empty(candidates: &[String]) -> String {
    candidates
        .iter()
        .find(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_default()
}

fn year_of(raw: &str) -> Option<i64> {
    if raw.len() < 4 {
        return None;
    }
    raw.get(0..4).and_then(|part| part.parse::<i64>().ok())
}

fn country_fa(code: &str) -> Option<&'static str> {
    match code.to_uppercase().as_str() {
        "US" => Some("آمریکا"),
        "GB" | "UK" => Some("بریتانیا"),
        "KR" => Some("کره جنوبی"),
        "KP" => Some("کره شمالی"),
        "IR" => Some("ایران"),
        "FR" => Some("فرانسه"),
        "DE" => Some("آلمان"),
        "JP" => Some("ژاپن"),
        "IT" => Some("ایتالیا"),
        "ES" => Some("اسپانیا"),
        "CA" => Some("کانادا"),
        "AU" => Some("استرالیا"),
        "IN" => Some("هند"),
        "CN" => Some("چین"),
        "HK" => Some("هنگ‌کنگ"),
        "TW" => Some("تایوان"),
        "RU" => Some("روسیه"),
        "TR" => Some("ترکیه"),
        "SE" => Some("سوئد"),
        "DK" => Some("دانمارک"),
        "NO" => Some("نروژ"),
        "FI" => Some("فنلاند"),
        "BE" => Some("بلژیک"),
        "NL" => Some("هلند"),
        "MX" => Some("مکزیک"),
        "BR" => Some("برزیل"),
        "AR" => Some("آرژانتین"),
        "PL" => Some("لهستان"),
        "CZ" => Some("چک"),
        "IE" => Some("ایرلند"),
        "NZ" => Some("نیوزیلند"),
        "ZA" => Some("آفریقای جنوبی"),
        "TH" => Some("تایلند"),
        "IL" => Some("اسرائیل"),
        "EG" => Some("مصر"),
        "AE" => Some("امارات"),
        _ => None,
    }
}

fn push_unique(list: &mut Vec<String>, label: &str) {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return;
    }
    if list.iter().any(|existing| existing == trimmed) {
        return;
    }
    list.push(trimmed.to_string());
}

fn countries_of(data: &Value) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();

    for country in arr(data, "production_countries") {
        let code = text(country, "iso_3166_1");
        let name = text(country, "name");
        match country_fa(&code) {
            Some(label) => push_unique(&mut result, label),
            None if !name.is_empty() => push_unique(&mut result, &name),
            None => push_unique(&mut result, &code),
        }
    }

    if result.is_empty() {
        for code in arr(data, "origin_country") {
            if let Some(code) = code.as_str() {
                match country_fa(code) {
                    Some(label) => push_unique(&mut result, label),
                    None => push_unique(&mut result, code),
                }
            }
        }
    }

    result.truncate(8);
    result
}

fn genre_names(data: &Value) -> Vec<String> {
    arr(data, "genres")
        .iter()
        .map(|genre| text(genre, "name"))
        .filter(|name| !name.is_empty())
        .take(6)
        .collect()
}

fn cast_of(data: &Value) -> Vec<Value> {
    arr(at(data, "credits"), "cast")
        .iter()
        .take(12)
        .map(|person| {
            json!({
                "name": text(person, "name"),
                "character": text(person, "character"),
            })
        })
        .filter(|member| {
            member
                .get("name")
                .and_then(Value::as_str)
                .map(|name| !name.is_empty())
                .unwrap_or(false)
        })
        .collect()
}

fn trailer_of(fa: &Value, en: &Value) -> String {
    let mut videos: Vec<&Value> = Vec::new();
    videos.extend(arr(at(fa, "videos"), "results"));
    videos.extend(arr(at(en, "videos"), "results"));

    let is_youtube = |video: &&Value| text(video, "site").eq_ignore_ascii_case("YouTube");
    let kind = |video: &&Value| text(video, "type");

    let chosen = videos
        .iter()
        .find(|video| is_youtube(video) && kind(video) == "Trailer" && video.get("official").and_then(Value::as_bool) == Some(true))
        .or_else(|| videos.iter().find(|video| is_youtube(video) && kind(video) == "Trailer"))
        ;

    match chosen {
        Some(video) => {
            let key = text(video, "key");
            if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'-'|b'_')) {
                String::new()
            } else {
                format!("https://www.youtube.com/watch?v={key}")
            }
        }
        None => String::new(),
    }
}

fn director_of(raw_type: &str, fa: &Value, en: &Value) -> String {
    if raw_type == "movie" {
        let crew = arr(at(en, "credits"), "crew");
        let directors: Vec<String> = crew
            .iter()
            .filter(|person| text(person, "job") == "Director")
            .map(|person| text(person, "name"))
            .take(2)
            .collect();
        return if directors.is_empty() {
            let fa_crew = arr(at(fa, "credits"), "crew");
            fa_crew
                .iter()
                .filter(|person| text(person, "job") == "Director")
                .map(|person| text(person, "name"))
                .take(2)
                .collect::<Vec<_>>()
                .join("، ")
        } else {
            directors.join("، ")
        };
    }

    let creators = arr(en, "created_by");
    if !creators.is_empty() {
        return creators
            .iter()
            .map(|person| text(person, "name"))
            .take(2)
            .collect::<Vec<_>>()
            .join("، ");
    }
    let fa_creators = arr(fa, "created_by");
    if !fa_creators.is_empty() {
        return fa_creators
            .iter()
            .map(|person| text(person, "name"))
            .take(2)
            .collect::<Vec<_>>()
            .join("، ");
    }

    let mut names: Vec<String> = Vec::new();
    for crew in arr(at(en, "credits"), "crew").iter() {
        let job = text(crew, "job");
        if job == "Executive Producer" || job == "Director" {
            let name = text(crew, "name");
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.truncate(2);
    names.join("، ")
}

fn seasons_of(en: &Value) -> Vec<Value> {
    arr(en, "seasons")
        .iter()
        .filter(|season| number(season, "season_number").unwrap_or(0) >= 1)
        .map(|season| {
            json!({
                "seasonNumber": number(season, "season_number").unwrap_or(0),
                "episodeCount": number(season, "episode_count").unwrap_or(0),
            })
        })
        .collect()
}

pub fn tmdb_key(state: &AppState) -> Option<String> {
    if let Ok(guard) = state.tmdb_key.read() {
        if let Some(key) = guard.as_ref() {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    env_tmdb_key()
}

pub(crate) async fn get_json(
    state: &AppState,
    path: &str,
    params: &[(&str, &str)],
) -> Result<Value, String> {
    let api_key = tmdb_key(state)
        .ok_or_else(|| "TMDB_API_KEY_MISSING: کلید TMDB تنظیم نشده است.".to_string())?;
    let is_bearer = api_key.starts_with("eyJ") && api_key.len() > 60;

    let mut url = reqwest::Url::parse(&format!("{TMDB_BASE}{path}"))
        .map_err(|error| format!("TMDB_URL_INVALID: {error}"))?;

    {
        let mut query = url.query_pairs_mut();
        for (key, value) in params.iter() {
            if !value.is_empty() {
                query.append_pair(key, value);
            }
        }
        if !is_bearer {
            query.append_pair("api_key", &api_key);
        }
    }

    let mut request = crate::commands::proxy::network_client(state)
        .get(url)
        .header("Accept", "application/json");
    if is_bearer {
        request = request.bearer_auth(&api_key);
    }

    send_json(request).await
}

async fn send_json(request:reqwest::RequestBuilder)->Result<Value,String>{
    let retry = request.try_clone();
    let first = request.send().await;
    let delay = match &first {
        Err(err) if err.is_timeout() || err.is_connect() => Some(1),
        Ok(r) if r.status().as_u16()==429 => r.headers().get("retry-after")
            .and_then(|v|v.to_str().ok()).and_then(|s|s.parse::<u64>().ok()).filter(|s|*s<=15),
        Ok(r) if matches!(r.status().as_u16(),502..=504) => Some(2),
        _=>None,
    };
    let response = if let (Some(delay),Some(retry))=(delay,retry) {
        tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
        retry.send().await
    } else {first}.map_err(|_|"TMDB_CONNECTION_FAILED".to_string())?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|_| "TMDB_RESPONSE_READ_FAILED".to_string())?;

    if !status.is_success() {
        return Err(format!("TMDB_HTTP_{}", status.as_u16()));
    }

    serde_json::from_str::<Value>(&body)
        .map_err(|error| format!("TMDB_RESPONSE_PARSE_FAILED: {error}"))
}

#[cfg(test)]
mod provider_tests {
    use super::*;
    use std::io::{Read,Write};

    async fn fixture(status:u16,body:&'static str)->Result<Value,String>{
        let socket=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr=socket.local_addr().unwrap();
        let service=std::thread::spawn(move || {
            for n in 0..if status==429 || status==503 {2} else {1} {
                let (mut stream,_)=socket.accept().unwrap();
                let mut buf=[0;4096];
                let _=stream.read(&mut buf).unwrap();
                let code=if n==0{status}else{200};
                write!(stream,"HTTP/1.1 {code} Test\r\nConnection: close\r\nRetry-After: 0\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let result=send_json(reqwest::Client::builder().no_proxy().build().unwrap()
            .get(format!("http://{addr}/fixture"))).await;
        service.join().unwrap();
        result
    }
    #[tokio::test]
    async fn http_status_handling_and_temporary_failures(){
        for n in [401,404,500] {
            assert_eq!(fixture(n,"private details").await.unwrap_err(),format!("TMDB_HTTP_{n}"));
        }
        for n in [429,503] {
            assert_eq!(fixture(n,"{\"id\":11}").await.unwrap()["id"],11);
        }
        assert!(fixture(200,"invalid json").await.unwrap_err().starts_with("TMDB_RESPONSE_PARSE_FAILED"));
    }

    #[test]
    fn unrelated_video_is_not_a_trailer(){
        let video=|kind:&str|json!({"videos":{"results":[{"site":"YouTube","key":"fixture","type":kind}]}});
        assert!(trailer_of(&video("Teaser"),&video("Featurette")).is_empty());
        assert!(trailer_of(&video("Interview"),&video("Trailer")).ends_with("fixture"));
    }
}

fn search_endpoint(media_type: &str) -> (&'static str, Option<&'static str>) {
    match media_type {
        "movie" => ("/search/movie", Some("year")),
        "tv" | "series" => ("/search/tv", Some("first_air_date_year")),
        _ => ("/search/multi", None),
    }
}

fn map_search_item(item: &Value, forced: Option<&str>) -> Option<Value> {
    let raw_kind = item
        .get("media_type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let kind = match forced {
        Some("movie") => "movie",
        Some("tv") | Some("series") => "series",
        _ => match raw_kind {
            "movie" => "movie",
            "tv" => "series",
            "person" => return None,
            _ => "movie",
        },
    };

    if forced.is_none() && raw_kind != "movie" && raw_kind != "tv" {
        return None;
    }

    let title = first_non_empty(&[
        text(item, "title"),
        text(item, "name"),
        text(item, "original_title"),
        text(item, "original_name"),
    ]);

    Some(json!({
        "tmdbId": number(item, "id").unwrap_or(0),
        "mediaType": kind,
        "title": title,
        "originalTitle": first_non_empty(&[
            text(item, "original_title"),
            text(item, "original_name"),
            text(item, "title"),
            text(item, "name"),
        ]),
        "year": year_of(&first_non_empty(&[
            text(item, "release_date"),
            text(item, "first_air_date"),
        ])),
        "posterUrl": poster_url(&text(item, "poster_path"), "w500"),
        "backdropUrl": poster_url(&text(item, "backdrop_path"), "w1280"),
        "overview": text(item, "overview"),
        "rating": (float(item, "vote_average") * 10.0).round() / 10.0,
    }))
}

pub(crate) fn poster_url(path: &str, size: &str) -> String {
    if path.is_empty() {
        String::new()
    } else {
        format!("{IMAGE_BASE}/{size}{path}")
    }
}

pub(crate) async fn details_value(
    state: &AppState,
    media_type: &str,
    tmdb_id: i64,
) -> Result<Value, String> {
    let raw_type = if media_type == "series" || media_type == "tv" {
        "tv"
    } else {
        "movie"
    };
    if tmdb_id <= 0 {
        return Err("شناسه TMDB نامعتبر است.".to_string());
    }

    let path = format!("/{raw_type}/{tmdb_id}");
    let fa_future = get_json(
        state,
        &path,
        &[("language", "fa-IR"), ("append_to_response", "credits,videos")],
    );
    let en_future = get_json(
        state,
        &path,
        &[("language", "en-US"), ("append_to_response", "credits,videos")],
    );
    let (fa_result, en_result) = tokio::join!(fa_future, en_future);

    if matches!((&fa_result,&en_result),(Err(a),Err(b)) if (a=="TMDB_HTTP_404") != (b=="TMDB_HTTP_404")) {
        return Err("TMDB_PARTIAL_FAILURE".into());
    }
    if fa_result.is_err() && en_result.is_err() {
        return Err(fa_result
            .err()
            .or_else(|| en_result.err())
            .unwrap_or_else(|| "TMDB_DETAILS_FAILED".to_string()));
    }

    let fa = fa_result.unwrap_or(Value::Null);
    let en = en_result.unwrap_or(Value::Null);

    for response in [&fa,&en].into_iter().filter(|v| !v.is_null()) {
        if response.get("id").and_then(Value::as_i64)!=Some(tmdb_id) ||
            !response.get(if raw_type=="tv" {"name"} else {"title"}).is_some_and(Value::is_string) {
            return Err("TMDB_INVALID_DETAILS".into());
        }
    }
    let title = first_non_empty(&[
        text(&fa, "title"),
        text(&fa, "name"),
        text(&en, "title"),
        text(&en, "name"),
    ]);
    let original_title = first_non_empty(&[
        text(&en, "original_title"),
        text(&en, "original_name"),
        text(&en, "title"),
        text(&en, "name"),
        title.clone(),
    ]);

    let genres = {
        let fa_genres = genre_names(&fa);
        if fa_genres.is_empty() {
            genre_names(&en)
        } else {
            fa_genres
        }
    };

    let countries = {
        let en_countries = countries_of(&en);
        if en_countries.is_empty() {
            countries_of(&fa)
        } else {
            en_countries
        }
    };

    let cast = {
        let en_cast = cast_of(&en);
        if en_cast.is_empty() {
            cast_of(&fa)
        } else {
            en_cast
        }
    };

    let runtime = if raw_type == "movie" {
        number(&en, "runtime").or_else(|| number(&fa, "runtime"))
    } else {
        arr(&en, "episode_run_time")
            .first()
            .and_then(Value::as_i64)
    };

    let seasons = seasons_of(&en);
    let episodes_total: i64 = seasons
        .iter()
        .filter_map(|season| season.get("episodeCount").and_then(Value::as_i64))
        .sum();
    let episodes_count = if seasons.is_empty() {
        number(&en, "number_of_episodes")
    } else if episodes_total > 0 {
        Some(episodes_total)
    } else {
        None
    };

    let seasons_count = if raw_type == "tv" {
        if seasons.is_empty() {
            number(&en, "number_of_seasons")
        } else {
            Some(seasons.len() as i64)
        }
    } else {
        None
    };

    let poster_path = first_non_empty(&[
        text(&fa, "poster_path"),
        text(&en, "poster_path"),
    ]);
    let backdrop_path = first_non_empty(&[
        text(&fa, "backdrop_path"),
        text(&en, "backdrop_path"),
    ]);

    Ok(json!({
        "tmdbId": tmdb_id,
        "partial": fa.is_null() || en.is_null(),
        "mediaType": if raw_type == "tv" { "series" } else { "movie" },
        "title": title,
        "originalTitle": original_title,
        "year": year_of(&first_non_empty(&[
            text(&fa, "release_date"),
            text(&fa, "first_air_date"),
            text(&en, "release_date"),
            text(&en, "first_air_date"),
        ])),
        "runtime": runtime,
        "seasonsCount": seasons_count,
        "episodesCount": episodes_count,
        "seasons": seasons,
        "rating": (float(&en, "vote_average") * 10.0).round() / 10.0,
        "genres": genres,
        "countries": countries,
        "director": director_of(raw_type, &fa, &en),
        "cast": cast,
        "adult": en.get("adult").and_then(Value::as_bool).unwrap_or(false),
        "overview": first_non_empty(&[text(&fa, "overview"), text(&en, "overview")]),
        "posterUrl": poster_url(&poster_path, "w500"),
        "backdropUrl": poster_url(&backdrop_path, "w1280"),
        "trailerUrl": trailer_of(&fa, &en),
    }))
}

// ---------------------------------------------------------------------------
// Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn tmdb_status(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    Ok(json!({ "configured": tmdb_key(&state).is_some() }))
}

#[tauri::command]
pub async fn tmdb_search(
    state: tauri::State<'_, AppState>,
    query: String,
    media_type: Option<String>,
    year: Option<String>,
    language: Option<String>,
) -> Result<Value, String> {
    let cleaned = query.trim().to_string();
    if cleaned.is_empty() {
        return Err("EMPTY_QUERY: عبارت جستجو وارد نشده است.".to_string());
    }

    let requested = media_type.unwrap_or_else(|| "multi".to_string());
    let (endpoint, year_param) = search_endpoint(&requested);
    let language = language.unwrap_or_else(|| "fa-IR".to_string());
    let year_value = year.unwrap_or_default();

    let mut params: Vec<(&str, &str)> = vec![
        ("query", cleaned.as_str()),
        ("language", language.as_str()),
        ("include_adult", "false"),
    ];
    if let Some(key) = year_param {
        if !year_value.trim().is_empty() {
            params.push((key, year_value.trim()));
        }
    }

    let data = get_json(&state, endpoint, &params).await?;
    let forced = if requested == "movie" {
        Some("movie")
    } else if requested == "tv" || requested == "series" {
        Some("series")
    } else {
        None
    };

    let results: Vec<Value> = arr(&data, "results")
        .iter()
        .filter_map(|item| map_search_item(item, forced))
        .take(16)
        .collect();

    Ok(json!({ "results": results }))
}

#[tauri::command]
pub async fn tmdb_details(
    state: tauri::State<'_, AppState>,
    media_type: String,
    tmdb_id: i64,
) -> Result<Value, String> {
    details_value(&state, &media_type, tmdb_id).await
}

#[tauri::command]
pub async fn tmdb_person_search(
    state: tauri::State<'_, AppState>,
    query: String,
    language: Option<String>,
) -> Result<Value, String> {
    let cleaned = query.trim().to_string();
    if cleaned.is_empty() {
        return Err("EMPTY_QUERY: نام بازیگر الزامی است.".to_string());
    }
    let language = language.unwrap_or_else(|| "fa-IR".to_string());

    let data = get_json(
        &state,
        "/search/person",
        &[
            ("query", cleaned.as_str()),
            ("language", language.as_str()),
            ("include_adult", "false"),
            ("page", "1"),
        ],
    )
    .await?;

    let results: Vec<Value> = arr(&data, "results")
        .iter()
        .take(8)
        .map(|person| {
            json!({
                "tmdbPersonId": number(person, "id").unwrap_or(0),
                "name": text(person, "name"),
                "originalName": first_non_empty(&[text(person, "original_name"), text(person, "name")]),
                "photoUrl": poster_url(&text(person, "profile_path"), "w300"),
                "bio": "",
                "nationality": "",
                "knownForDepartment": text(person, "known_for_department"),
            })
        })
        .collect();

    Ok(json!({ "results": results }))
}

#[tauri::command]
pub async fn tmdb_person_details(
    state: tauri::State<'_, AppState>,
    person_id: i64,
) -> Result<Value, String> {
    if person_id <= 0 {
        return Err("شناسه بازیگر نامعتبر است.".to_string());
    }

    let path = format!("/person/{person_id}");
    let fa_future = get_json(&state, &path, &[("language", "fa-IR")]);
    let en_future = get_json(&state, &path, &[("language", "en-US")]);
    let (fa_result, en_result) = tokio::join!(fa_future, en_future);

    if fa_result.is_err() && en_result.is_err() {
        return Err(fa_result
            .err()
            .or_else(|| en_result.err())
            .unwrap_or_else(|| "TMDB_PERSON_DETAILS_FAILED".to_string()));
    }

    let fa = fa_result.unwrap_or(Value::Null);
    let en = en_result.unwrap_or(Value::Null);

    let place_of_birth = first_non_empty(&[
        text(&en, "place_of_birth"),
        text(&fa, "place_of_birth"),
    ]);
    let nationality = place_of_birth
        .split(',')
        .next_back()
        .map(|part| part.trim().to_string())
        .unwrap_or_default();

    let profile_path = first_non_empty(&[
        text(&fa, "profile_path"),
        text(&en, "profile_path"),
    ]);

    Ok(json!({
        "tmdbPersonId": person_id,
        "name": first_non_empty(&[text(&fa, "name"), text(&en, "name")]),
        "originalName": first_non_empty(&[text(&en, "name"), text(&fa, "name")]),
        "photoUrl": poster_url(&profile_path, "w500"),
        "bio": first_non_empty(&[text(&fa, "biography"), text(&en, "biography")]),
        "nationality": nationality,
        "knownForDepartment": text(&en, "known_for_department"),
    }))
}

/// جستجو و دریافت جزئیات در یک فراخوانی (برای تکمیل خودکار یک اثر).
/// این تابع خودش منطق را تکرار می‌کند (به‌جای فراخوانی Command دیگر) تا وابستگی
/// به `tauri::State` درون‌تابعی ایجاد نشود.
#[tauri::command]
pub async fn tmdb_search_and_fetch(
    state: tauri::State<'_, AppState>,
    query: String,
    kind: Option<String>,
) -> Result<Value, String> {
    let kind = kind.unwrap_or_else(|| "movie".to_string());
    let cleaned = query.trim().to_string();
    if cleaned.is_empty() {
        return Err("EMPTY_QUERY: عبارت جستجو وارد نشده است.".to_string());
    }

    if kind == "person" {
        let search = get_json(
            &state,
            "/search/person",
            &[
                ("query", cleaned.as_str()),
                ("language", "fa-IR"),
                ("include_adult", "false"),
                ("page", "1"),
            ],
        )
        .await?;

        let person_id = arr(&search, "results")
            .first()
            .and_then(|person| person.get("id"))
            .and_then(Value::as_i64)
            .ok_or_else(|| "NOT_FOUND: بازیگری با این نام پیدا نشد.".to_string())?;

        let path = format!("/person/{person_id}");
        let (fa_result, en_result) = tokio::join!(
            get_json(&state, &path, &[("language", "fa-IR")]),
            get_json(&state, &path, &[("language", "en-US")])
        );
        let fa = fa_result.unwrap_or(Value::Null);
        let en = en_result.unwrap_or(Value::Null);
        let place_of_birth = first_non_empty(&[
            text(&en, "place_of_birth"),
            text(&fa, "place_of_birth"),
        ]);
        let nationality = place_of_birth
            .split(',')
            .next_back()
            .map(|part| part.trim().to_string())
            .unwrap_or_default();
        let profile_path = first_non_empty(&[
            text(&fa, "profile_path"),
            text(&en, "profile_path"),
        ]);

        return Ok(json!({
            "tmdbPersonId": person_id,
            "name": first_non_empty(&[text(&fa, "name"), text(&en, "name")]),
            "originalName": first_non_empty(&[text(&en, "name"), text(&fa, "name")]),
            "photoUrl": poster_url(&profile_path, "w500"),
            "bio": first_non_empty(&[text(&fa, "biography"), text(&en, "biography")]),
            "nationality": nationality,
            "knownForDepartment": text(&en, "known_for_department"),
        }));
    }

    let requested = if kind == "series" || kind == "tv" {
        "series"
    } else {
        "movie"
    };
    let endpoint = if requested == "series" {
        "/search/tv"
    } else {
        "/search/movie"
    };

    let search = get_json(
        &state,
        endpoint,
        &[
            ("query", cleaned.as_str()),
            ("language", "fa-IR"),
            ("include_adult", "false"),
        ],
    )
    .await?;

    let key = super::media::normalize_title(&cleaned);
    let results = arr(&search, "results");
    let mut exact = results.iter().filter(|row| {
        !key.is_empty() && ["title","original_title","name","original_name"].iter()
            .any(|k| super::media::normalize_title(&text(row,k)) == key)
    });
    let first = exact.next().filter(|_| exact.next().is_none())
        .ok_or_else(|| "NOT_FOUND: تطبیق یکتا پیدا نشد. بررسی دستی لازم است.".to_string())?;
    let id = first
        .get("id")
        .and_then(Value::as_i64)
        .unwrap_or_default();

    details_value(&state, requested, id).await
}
