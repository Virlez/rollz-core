use crate::*;
use js_sys::{Function, Promise};
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
fn to_js<T: Serialize>(v: &T) -> std::result::Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(v).map_err(|e| JsValue::from_str(&e.to_string()))
}
fn from_js<T: DeserializeOwned>(v: JsValue) -> std::result::Result<T, JsValue> {
    serde_wasm_bindgen::from_value(v).map_err(|e| JsValue::from_str(&e.to_string()))
}
fn into_js_error(e: RollError) -> JsValue {
    JsValue::from_str(&e.to_string())
}
fn draw_error(v: JsValue) -> RollError {
    RollError(
        v.as_string()
            .or_else(|| {
                js_sys::Reflect::get(&v, &JsValue::from_str("message"))
                    .ok()?
                    .as_string()
            })
            .unwrap_or_else(|| "Random provider failed".into()),
    )
}
async fn numbers(value: std::result::Result<JsValue, JsValue>) -> Result<Vec<u32>> {
    let raw = value.map_err(draw_error)?;
    let resolved = JsFuture::from(Promise::resolve(&raw))
        .await
        .map_err(draw_error)?;
    let ns: Vec<f64> = from_js(resolved).map_err(draw_error)?;
    ns.into_iter()
        .map(|n| {
            if n.fract() == 0.0 && n >= 1.0 && n <= u32::MAX as f64 {
                Ok(n as u32)
            } else {
                Err(RollError("Random provider returned invalid dice".into()))
            }
        })
        .collect()
}
#[wasm_bindgen]
pub fn parse_request(input: &str) -> std::result::Result<JsValue, JsValue> {
    to_js(&parse_roll_request(input).map_err(into_js_error)?)
}
#[wasm_bindgen]
pub fn parse_tokens(input: &str) -> std::result::Result<JsValue, JsValue> {
    to_js(&parse_formula(input).map_err(into_js_error)?)
}
#[wasm_bindgen]
pub fn describe_tokens(tokens: JsValue) -> std::result::Result<String, JsValue> {
    Ok(describe_formula(&from_js::<Vec<Token>>(tokens)?))
}
#[wasm_bindgen]
pub fn validate_roll(
    input: &str,
    mode: JsValue,
    limits: JsValue,
) -> std::result::Result<JsValue, JsValue> {
    let (request, _) =
        prepare_roll(input, from_js(mode)?, &from_js(limits)?).map_err(into_js_error)?;
    to_js(&request)
}
#[wasm_bindgen]
pub fn validate_parsed(request: JsValue, limits: JsValue) -> std::result::Result<JsValue, JsValue> {
    let request = from_js(request)?;
    validate_request(&request, &from_js(limits)?).map_err(into_js_error)?;
    to_js(&request)
}
#[wasm_bindgen]
pub async fn evaluate(
    tokens: JsValue,
    mode: JsValue,
    draw: Function,
) -> std::result::Result<JsValue, JsValue> {
    let tokens = from_js::<Vec<Token>>(tokens)?;
    let result = evaluate_tokens(&tokens, from_js(mode)?, |count, sides| {
        numbers(draw.call2(&JsValue::UNDEFINED, &count.into(), &sides.into()))
    })
    .await
    .map_err(into_js_error)?;
    to_js(&result)
}
#[wasm_bindgen]
pub async fn execute(
    input: String,
    mode: JsValue,
    limits: JsValue,
    draw: Function,
) -> std::result::Result<JsValue, JsValue> {
    let result = execute_roll_indexed(
        &input,
        from_js(mode)?,
        &from_js(limits)?,
        |index, count, sides| {
            numbers(draw.call3(
                &JsValue::UNDEFINED,
                &(index as u32).into(),
                &count.into(),
                &sides.into(),
            ))
        },
    )
    .await
    .map_err(into_js_error)?;
    to_js(&result)
}
