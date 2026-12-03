use reqwest::{Client, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

use crate::{
    Event, Host, ToolSpec, ToolStatus, chat_cards::ChatCard, tool_result::ToolFailure, transport,
};

pub(crate) const CURRENT: &str = "current_weather";
pub(crate) const LABEL: &str = "Open-Meteo";
const GEOCODING: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Unit {
    #[default]
    Celsius,
    Fahrenheit,
}

impl Unit {
    fn query(self) -> &'static str {
        match self {
            Self::Celsius => "celsius",
            Self::Fahrenheit => "fahrenheit",
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WeatherRequest {
    location: String,
    country_code: Option<String>,
    region: Option<String>,
    #[serde(default)]
    temperature_unit: Unit,
    days_ahead: Option<u8>,
}

#[derive(Deserialize)]
struct GeocodingResponse {
    #[serde(default)]
    results: Vec<Place>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Place {
    name: String,
    country: Option<String>,
    country_code: Option<String>,
    admin1: Option<String>,
    admin2: Option<String>,
    latitude: f64,
    longitude: f64,
    #[serde(skip_serializing)]
    population: Option<u64>,
}

#[derive(Deserialize)]
struct ForecastResponse {
    timezone: String,
    utc_offset_seconds: i32,
    current: Conditions,
    daily: Option<Daily>,
}

#[derive(Deserialize)]
struct Conditions {
    time: String,
    temperature_2m: Option<f64>,
    apparent_temperature: Option<f64>,
    weather_code: Option<u8>,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    #[serde(default)]
    temperature_2m_min: Vec<Option<f64>>,
    #[serde(default)]
    temperature_2m_max: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<u8>>,
    #[serde(default)]
    weather_code: Vec<Option<u8>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    status: &'static str,
    place: Place,
    local_time: String,
    timezone: String,
    utc_offset_seconds: i32,
    temperature: f64,
    feels_like: Option<f64>,
    unit: &'static str,
    conditions: Option<&'static str>,
    forecast: Vec<Day>,
    source: Source,
}

#[derive(Clone, Debug, Serialize)]
struct Day {
    date: String,
    low: Option<f64>,
    high: Option<f64>,
    precipitation_probability_max: Option<u8>,
    conditions: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
struct Source {
    name: &'static str,
    url: String,
    data_type: &'static str,
}

enum Outcome {
    Weather(Box<Report>),
    LocationIssue(String),
}

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: CURRENT,
        description: "Get current conditions or a short forecast for a named place. Use days_ahead for rain or outdoor plans. Call once per place. Daily values show the maximum chance of precipitation, with no information on its duration or intensity. Clarify comparable location matches. Use other sources for climate or past weather.",
        schema: json!({"type":"object","properties":{
            "location":{"type":"string","description":"City or locality from the user's weather question. Use the base form of inflected place names."},
            "country_code":{"type":"string","description":"Two-letter country code if known from the conversation."},
            "region":{"type":"string","description":"State or region if known from the conversation."},
            "temperature_unit":{"type":"string","enum":["celsius","fahrenheit"],"description":"Use the requested or known preferred unit. Default: Celsius."},
            "days_ahead":{"type":"integer","minimum":0,"maximum":6,"description":"Number of days after today. Today is included automatically: 0 is today, 1 reaches tomorrow, 2 covers today and the next two days. Omit for current conditions only."}
        },"required":["location"],"additionalProperties":false}),
    }
}

pub(crate) async fn execute(
    arguments: &str,
    host: &impl Host,
    cancel: &CancellationToken,
) -> Result<String, ToolFailure> {
    let request = parse(arguments)?;
    let outcome = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(ToolFailure::canceled()),
        result = tokio::time::timeout(Duration::from_secs(14), fetch(request)) => result
            .map_err(|_| ToolFailure::new(ToolStatus::RetryableError, "The weather service timed out."))?,
    }?;
    match outcome {
        Outcome::Weather(report) => {
            let result = serde_json::to_string(&report).map_err(|error| error.to_string())?;
            if host.chat_cards_available() && !cancel.is_cancelled() {
                host.emit(Event::ChatCard {
                    card: ChatCard::Weather(*report),
                    caption: None,
                });
            }
            Ok(result)
        }
        Outcome::LocationIssue(result) => Ok(result),
    }
}

fn parse(arguments: &str) -> Result<WeatherRequest, ToolFailure> {
    let mut request: WeatherRequest = serde_json::from_str(arguments)
        .map_err(|_| "Enter a city name and optional country or region.")?;
    request.location = request.location.trim().into();
    if !locality(&request.location)
        || request
            .region
            .as_deref()
            .is_some_and(|region| !locality(region.trim()))
        || request.country_code.as_deref().is_some_and(|code| {
            code.len() != 2 || !code.bytes().all(|byte| byte.is_ascii_alphabetic())
        })
    {
        return Err(
            "Enter a city name, with an optional two-letter country code and region.".into(),
        );
    }
    if request.days_ahead.is_some_and(|days| days > 6) {
        return Err("Supply days_ahead from zero to six. Today is included automatically.".into());
    }
    Ok(request)
}

fn locality(text: &str) -> bool {
    let size = text.chars().count();
    (2..=100).contains(&size)
        && text.chars().any(char::is_alphabetic)
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '@'))
}

fn geocoding_language(location: &str) -> &'static str {
    if location
        .chars()
        .any(|c| matches!(c, 'і' | 'ї' | 'є' | 'ґ' | 'І' | 'Ї' | 'Є' | 'Ґ'))
    {
        "uk"
    } else if location
        .chars()
        .any(|c| ('\u{0400}'..='\u{052f}').contains(&c))
    {
        "ru"
    } else {
        "en"
    }
}

async fn fetch(request: WeatherRequest) -> Result<Outcome, ToolFailure> {
    let client = transport::client().map_err(|_| {
        ToolFailure::new(
            ToolStatus::Unavailable,
            "The weather connection could not be initialized.",
        )
    })?;
    let country = request.country_code.as_deref().map(str::to_ascii_uppercase);
    let mut geo = Url::parse(GEOCODING).expect("fixed geocoding URL");
    geo.query_pairs_mut().extend_pairs([
        ("name", request.location.as_str()),
        ("language", geocoding_language(&request.location)),
        ("count", "12"),
    ]);
    if let Some(country) = &country {
        geo.query_pairs_mut().append_pair("countryCode", country);
    }
    let GeocodingResponse { results } = get(&client, geo).await?;
    let places = results
        .into_iter()
        .filter(|place| {
            country
                .as_deref()
                .is_none_or(|code| place.country_code.as_deref() == Some(code))
                && request.region.as_deref().is_none_or(|region| {
                    let region = region.trim().to_lowercase();
                    [&place.admin1, &place.admin2]
                        .into_iter()
                        .flatten()
                        .any(|name| name.to_lowercase() == region)
                })
        })
        .collect::<Vec<_>>();
    if places.is_empty() {
        return Ok(Outcome::LocationIssue(
            json!({"status":"place_not_found","source":LABEL,"location":request.location})
                .to_string(),
        ));
    }
    let Some(place) = choose(&places) else {
        return Ok(Outcome::LocationIssue(json!({"status":"ambiguous_location","source":LABEL,"alternatives":places.iter().take(5).collect::<Vec<_>>()}).to_string()));
    };
    let days = request.days_ahead.map(|days| days + 1);
    let url = forecast_url(place, request.temperature_unit, days);
    let data: ForecastResponse = get(&client, url.clone()).await?;
    let report = weather_result(place, data, request.temperature_unit, days, &url)?;
    Ok(Outcome::Weather(Box::new(report)))
}

fn forecast_url(place: &Place, unit: Unit, days: Option<u8>) -> Url {
    let mut url = Url::parse(FORECAST).expect("fixed forecast URL");
    url.query_pairs_mut()
        .append_pair("latitude", &place.latitude.to_string())
        .append_pair("longitude", &place.longitude.to_string())
        .append_pair(
            "current",
            "temperature_2m,apparent_temperature,weather_code",
        )
        .append_pair("temperature_unit", unit.query())
        .append_pair("timezone", "auto")
        .append_pair("forecast_days", &days.unwrap_or(1).to_string());
    if days.is_some() {
        url.query_pairs_mut().append_pair(
            "daily",
            "temperature_2m_min,temperature_2m_max,precipitation_probability_max,weather_code",
        );
    }
    url
}

fn choose(places: &[Place]) -> Option<&Place> {
    let first = places.first()?;
    if places.len() == 1 {
        return Some(first);
    }
    let population = first.population.unwrap_or_default();
    // Keep a well-known, dominant match such as Paris. Ask when similarly
    // sized locations share a name.
    let largest_alternative = places[1..]
        .iter()
        .filter_map(|place| place.population)
        .max()
        .unwrap_or_default();
    (population >= 100_000 && population / 4 >= largest_alternative).then_some(first)
}

async fn get<T: DeserializeOwned>(client: &Client, url: Url) -> Result<T, ToolFailure> {
    let response = client.get(url).send().await.map_err(|_| {
        ToolFailure::new(
            ToolStatus::Unavailable,
            "The weather service could not be reached.",
        )
    })?;
    if response.status().as_u16() == 429 || response.status().is_server_error() {
        return Err(ToolFailure::new(
            ToolStatus::RetryableError,
            "The weather service is temporarily unavailable.",
        ));
    }
    let value = transport::read_metadata(response).await.ok_or_else(|| {
        ToolFailure::new(
            ToolStatus::Unavailable,
            "The weather service did not return usable data.",
        )
    })?;
    serde_json::from_value(value).map_err(|_| {
        ToolFailure::new(
            ToolStatus::Unavailable,
            "The weather service returned an unexpected response.",
        )
    })
}

fn weather_result(
    place: &Place,
    data: ForecastResponse,
    unit: Unit,
    days: Option<u8>,
    url: &Url,
) -> Result<Report, ToolFailure> {
    let temperature = data.current.temperature_2m.ok_or_else(|| {
        ToolFailure::new(
            ToolStatus::Unavailable,
            "Current temperature is missing for this location.",
        )
    })?;
    if data.current.time.is_empty() || data.timezone.is_empty() {
        return Err(ToolFailure::new(
            ToolStatus::Unavailable,
            "The weather result has no timestamp or time zone.",
        ));
    }
    let forecast = match (days, data.daily) {
        (Some(days), Some(daily)) => daily
            .time
            .into_iter()
            .take(days as usize)
            .enumerate()
            .filter_map(|(index, date)| {
                let low = daily.temperature_2m_min.get(index).copied().flatten();
                let high = daily.temperature_2m_max.get(index).copied().flatten();
                let precipitation_probability_max = daily
                    .precipitation_probability_max
                    .get(index)
                    .copied()
                    .flatten()
                    .filter(|value| *value <= 100);
                let conditions = daily
                    .weather_code
                    .get(index)
                    .copied()
                    .flatten()
                    .and_then(weather_summary);
                (low.is_some()
                    || high.is_some()
                    || precipitation_probability_max.is_some()
                    || conditions.is_some())
                .then_some(Day {
                    date,
                    low,
                    high,
                    precipitation_probability_max,
                    conditions,
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    Ok(Report {
        status: "current",
        place: place.clone(),
        local_time: data.current.time,
        timezone: data.timezone,
        utc_offset_seconds: data.utc_offset_seconds,
        temperature,
        feels_like: data.current.apparent_temperature,
        unit: unit.symbol(),
        conditions: data.current.weather_code.and_then(weather_summary),
        source: Source {
            name: LABEL,
            url: url.to_string(),
            data_type: if forecast.is_empty() {
                "modelled_current_conditions"
            } else {
                "modelled_weather_forecast"
            },
        },
        forecast,
    })
}

fn weather_summary(code: u8) -> Option<&'static str> {
    Some(match code {
        0 => "Clear",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 | 63 | 65 => "Rain",
        66 | 67 => "Freezing rain",
        71 | 73 | 75 | 77 => "Snow",
        80..=82 => "Rain showers",
        85 | 86 => "Snow showers",
        95 | 96 | 99 => "Thunderstorms",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, country: &str, population: u64) -> Place {
        Place {
            name: name.into(),
            country: Some(country.into()),
            country_code: None,
            admin1: None,
            admin2: None,
            latitude: 48.85,
            longitude: 2.35,
            population: Some(population),
        }
    }

    #[test]
    fn selects_dominant_city_and_leaves_comparable_matches_ambiguous() {
        let matches = [
            place("Paris", "France", 2_000_000),
            place("Paris", "United States", 25_000),
        ];
        assert_eq!(choose(&matches).unwrap().country.as_deref(), Some("France"));
        let matches = [
            place("Springfield", "United States", 167_000),
            place("Springfield", "United States", 155_000),
        ];
        assert!(choose(&matches).is_none());
    }

    #[test]
    fn keeps_native_place_names_searchable() {
        assert_eq!(geocoding_language("Париж"), "ru");
        assert_eq!(geocoding_language("Київ"), "uk");
        assert_eq!(geocoding_language("Paris"), "en");
    }

    #[test]
    fn preserves_provider_time_units_and_attribution() {
        let paris = place("Paris", "France", 2_000_000);
        let data = serde_json::from_value(json!({
            "timezone":"Europe/Paris","utc_offset_seconds":3600,
            "current":{"time":"2026-12-02T08:30","temperature_2m":41.2,"apparent_temperature":38.1,"weather_code":3}
        })).unwrap();
        let url = forecast_url(&paris, Unit::Fahrenheit, None);
        let output = serde_json::to_value(
            weather_result(&paris, data, Unit::Fahrenheit, None, &url).unwrap(),
        )
        .unwrap();
        assert_eq!(output["temperature"], 41.2);
        assert_eq!(output["unit"], "°F");
        assert_eq!(output["local_time"], "2026-12-02T08:30");
        assert_eq!(output["timezone"], "Europe/Paris");
        assert_eq!(output["source"]["name"], "Open-Meteo");
        assert_eq!(output["source"]["url"], url.as_str());
    }

    #[test]
    fn forecast_keeps_requested_local_days_and_missing_values() {
        let paris = place("Paris", "France", 2_000_000);
        let request = parse(r#"{"location":"Paris","days_ahead":2}"#).unwrap();
        assert!(parse(r#"{"location":"Paris","days_ahead":7}"#).is_err());
        let days = request.days_ahead.map(|days| days + 1);
        let url = forecast_url(&paris, request.temperature_unit, days);
        assert!(
            url.query_pairs()
                .any(|(key, value)| key == "forecast_days" && value == "3")
        );
        let data = serde_json::from_value(json!({
            "timezone":"Europe/Paris","utc_offset_seconds":3600,
            "current":{"time":"2026-12-02T08:30","temperature_2m":5.2},
            "daily":{"time":["2026-12-02","2026-12-03","2026-12-04"],
                "temperature_2m_min":[2,1,0],"temperature_2m_max":[6,7,5],
                "precipitation_probability_max":[30,null,0],"weather_code":[3,61,1]}
        }))
        .unwrap();
        let report = weather_result(&paris, data, request.temperature_unit, days, &url).unwrap();
        assert_eq!(report.forecast.len(), 3);
        assert_eq!(report.forecast[1].date, "2026-12-03");
        assert_eq!(report.forecast[1].precipitation_probability_max, None);
        assert_eq!(report.forecast[1].conditions, Some("Rain"));
    }
}
