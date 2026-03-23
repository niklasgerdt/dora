use gloo_net::http::Request;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use yew::prelude::*;

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct TableMeta { table: String }

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct ColumnMeta {
    name: String,
    data_type: String,
    nullable: bool,
    has_default: bool,
}

#[function_component(App)]
fn app() -> Html {
    let schema = use_state(|| "dora".to_string());
    let tables = use_state(|| Vec::<TableMeta>::new());
    let selected_table = use_state(|| None as Option<String>);
    let columns = use_state(|| Vec::<ColumnMeta>::new());

    let create_body = use_state(|| "{}".to_string());
    let update_body = use_state(|| "{}".to_string());
    let row_id = use_state(|| "".to_string());
    let output = use_state(|| String::new());

    // Fetch tables when schema changes
    {
        let schema = schema.clone();
        let tables = tables.clone();
        use_effect_with(schema.clone(), move |sch| {
            let sch = sch.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let url = format!("/api/_meta/{}/tables", sch);
                match Request::get(&url).send().await {
                    Ok(resp) => match resp.json::<Vec<TableMeta>>().await {
                        Ok(list) => tables.set(list),
                        Err(e) => web_log(&format!("Failed to parse tables: {}", e)),
                    },
                    Err(e) => web_log(&format!("Failed to fetch tables: {}", e)),
                }
            });
            || ()
        });
    }

    // Fetch columns when selected_table changes
    {
        let schema = schema.clone();
        let selected_table = selected_table.clone();
        let columns = columns.clone();
        use_effect_with(selected_table.clone(), move |tbl| {
            let tbl = tbl.clone();
            let sch = (*schema).clone();
            if let Some(t) = tbl {
                wasm_bindgen_futures::spawn_local(async move {
                    let url = format!("/api/_meta/{}/{}/columns", sch, t);
                    match Request::get(&url).send().await {
                        Ok(resp) => match resp.json::<Vec<ColumnMeta>>().await {
                            Ok(list) => columns.set(list),
                            Err(e) => web_log(&format!("Failed to parse columns: {}", e)),
                        },
                        Err(e) => web_log(&format!("Failed to fetch columns: {}", e)),
                    }
                });
            } else {
                columns.set(Vec::new());
            }
            || ()
        });
    }

    // Handlers
    let on_schema_input = {
        let schema = schema.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            schema.set(input.value());
        })
    };

    let on_select_table = {
        let selected_table = selected_table.clone();
        Callback::from(move |t: String| {
            selected_table.set(Some(t));
        })
    };

    let on_create_body = {
        let create_body = create_body.clone();
        Callback::from(move |e: InputEvent| {
            let ta: web_sys::HtmlTextAreaElement = e.target_unchecked_into();
            create_body.set(ta.value());
        })
    };

    let on_update_body = {
        let update_body = update_body.clone();
        Callback::from(move |e: InputEvent| {
            let ta: web_sys::HtmlTextAreaElement = e.target_unchecked_into();
            update_body.set(ta.value());
        })
    };

    let on_row_id = {
        let row_id = row_id.clone();
        Callback::from(move |e: InputEvent| {
            let input: web_sys::HtmlInputElement = e.target_unchecked_into();
            row_id.set(input.value());
        })
    };

    // Actions: create/read/update/delete
    let do_create = {
        let schema = schema.clone();
        let selected_table = selected_table.clone();
        let create_body = create_body.clone();
        let output = output.clone();
        Callback::from(move |_| {
            let sch = (*schema).clone();
            let table = (*selected_table).clone();
            let body = (*create_body).clone();
            let output = output.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(t) = table {
                    match serde_json::from_str::<JsonValue>(&body) {
                        Ok(json) => {
                            let url = format!("/api/{}/{}", sch, t);
                            let resp = Request::post(&url).json(&json).unwrap().send().await;
                            match resp {
                                Ok(r) => {
                                    let status = r.status();
                                    let text = r.text().await.unwrap_or_default();
                                    output.set(format!("POST {} -> {}\n{}", url, status, text));
                                }
                                Err(e) => output.set(format!("POST error: {}", e)),
                            }
                        }
                        Err(e) => output.set(format!("Invalid JSON: {}", e)),
                    }
                } else {
                    output.set("Select a table first".into());
                }
            });
        })
    };

    let do_read = {
        let schema = schema.clone();
        let selected_table = selected_table.clone();
        let row_id = row_id.clone();
        let output = output.clone();
        Callback::from(move |_| {
            let sch = (*schema).clone();
            let table = (*selected_table).clone();
            let id = (*row_id).clone();
            let output = output.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(t) = table {
                    if id.is_empty() { output.set("Enter id".into()); return; }
                    let url = format!("/api/{}/{}/{}", sch, t, id);
                    match Request::get(&url).send().await {
                        Ok(r) => {
                            let status = r.status();
                            let text = r.text().await.unwrap_or_default();
                            output.set(format!("GET {} -> {}\n{}", url, status, text));
                        }
                        Err(e) => output.set(format!("GET error: {}", e)),
                    }
                } else {
                    output.set("Select a table first".into());
                }
            });
        })
    };

    let do_update = {
        let schema = schema.clone();
        let selected_table = selected_table.clone();
        let update_body = update_body.clone();
        let row_id = row_id.clone();
        let output = output.clone();
        Callback::from(move |_| {
            let sch = (*schema).clone();
            let table = (*selected_table).clone();
            let body = (*update_body).clone();
            let id = (*row_id).clone();
            let output = output.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(t) = table {
                    if id.is_empty() { output.set("Enter id".into()); return; }
                    match serde_json::from_str::<JsonValue>(&body) {
                        Ok(json) => {
                            let url = format!("/api/{}/{}/{}", sch, t, id);
                            let resp = Request::patch(&url).json(&json).unwrap().send().await;
                            match resp {
                                Ok(r) => {
                                    let status = r.status();
                                    let text = r.text().await.unwrap_or_default();
                                    output.set(format!("PATCH {} -> {}\n{}", url, status, text));
                                }
                                Err(e) => output.set(format!("PATCH error: {}", e)),
                            }
                        }
                        Err(e) => output.set(format!("Invalid JSON: {}", e)),
                    }
                } else {
                    output.set("Select a table first".into());
                }
            });
        })
    };

    let do_delete = {
        let schema = schema.clone();
        let selected_table = selected_table.clone();
        let row_id = row_id.clone();
        let output = output.clone();
        Callback::from(move |_| {
            let sch = (*schema).clone();
            let table = (*selected_table).clone();
            let id = (*row_id).clone();
            let output = output.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(t) = table {
                    if id.is_empty() { output.set("Enter id".into()); return; }
                    let url = format!("/api/{}/{}/{}", sch, t, id);
                    match Request::delete(&url).send().await {
                        Ok(r) => {
                            let status = r.status();
                            let text = r.text().await.unwrap_or_default();
                            output.set(format!("DELETE {} -> {}\n{}", url, status, text));
                        }
                        Err(e) => output.set(format!("DELETE error: {}", e)),
                    }
                } else {
                    output.set("Select a table first".into());
                }
            });
        })
    };

    html! {
        <>
        <div class="panel">
            <h2>{"Schema"}</h2>
            <div class="spacer"/>
            <label for="schema">{"Schema name"}</label>
            <input id="schema" value={(*schema).clone()} oninput={on_schema_input} />
        </div>

        <div class="panel">
            <h2>{"Tables"}</h2>
            <div class="spacer"/>
            if tables.is_empty() {
                <div class="muted">{"No tables found (check /api/_meta/<schema>/tables)."}</div>
            } else {
                <ul>
                { for tables.iter().map(|t| {
                    let name = t.table.clone();
                    let active = (*selected_table) == Some(name.clone());
                    let cb = {
                        let name = name.clone();
                        let on_select_table = on_select_table.clone();
                        Callback::from(move |_| on_select_table.emit(name.clone()))
                    };
                    html!{ <li class={classes!(if active {"active"} else {""})} onclick={cb}>{ name }</li> }
                }) }
                </ul>
            }
        </div>

        <div class="panel" style="grid-column: 1 / span 2;">
            <h2>{"Columns & Actions"}</h2>
            if let Some(t) = (*selected_table).clone() {
                <div class="spacer"/>
                <div class="muted">{ format!("Selected: {}.{}", *schema, t) }</div>
                <div class="spacer"/>
                if columns.is_empty() {
                    <div class="muted">{"No columns metadata found."}</div>
                } else {
                    <pre>{ serde_json::to_string_pretty(&*columns).unwrap_or_default() }</pre>
                }
                <div class="spacer"/>
                <div class="row">
                    <div style="flex:1">
                        <label>{"Row id"}</label>
                        <input value={(*row_id).clone()} oninput={on_row_id} placeholder="numeric id" />
                    </div>
                    <button class="btn secondary" onclick={do_read.clone()}>{"Read"}</button>
                    <button class="btn secondary" onclick={do_delete.clone()}>{"Delete"}</button>
                </div>
                <div class="spacer"/>
                <div class="row">
                    <div style="flex:1">
                        <label>{"Create JSON"}</label>
                        <textarea value={(*create_body).clone()} oninput={on_create_body} placeholder="{\n  \"name\": \"Acme\"\n}"></textarea>
                    </div>
                    <button class="btn" onclick={do_create.clone()}>{"Create"}</button>
                </div>
                <div class="spacer"/>
                <div class="row">
                    <div style="flex:1">
                        <label>{"Update JSON (PATCH)"}</label>
                        <textarea value={(*update_body).clone()} oninput={on_update_body} placeholder="{\n  \"external_id\": \"ext-1\"\n}"></textarea>
                    </div>
                    <button class="btn" onclick={do_update.clone()}>{"Update"}</button>
                </div>
                <div class="spacer"/>
                <label>{"Output"}</label>
                <pre>{ (*output).clone() }</pre>
            } else {
                <div class="spacer"/>
                <div class="muted">{"Select a table to see columns and perform actions."}</div>
            }
        </div>
        </>
    }
}

fn web_log(msg: &str) { log::info!(target: "dora-ui", "{}", msg); }

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    let _ = wasm_logger::init(wasm_logger::Config::default());
    yew::Renderer::<App>::new().render();
}
