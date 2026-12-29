//! `polypack.toml` 的 `[[plugins]]` 保注释编辑（纯函数，返回修改后的文档）。
//!
//! 只动目标条目的目标键；其他段、未知键、注释与格式均由 `toml_edit` 原样保留。

use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::project_edit::ProjectDoc;
use crate::project_edit::doc::set_value;

use super::grants::{
    valid_config_plugin_id, validate_grants, validate_relative_config_path, validate_sri,
};
use super::model::{
    AddPluginInput, Grants, PluginConfigEntry, TrustRootRef, TrustSource, validate_trust_root,
};

fn normalize_optional(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// 校验新增条目输入（id / 相对路径 / 摘要 / 成对安全字段 / 信任根）。
pub fn validate_add_input(input: &AddPluginInput) -> Result<AddPluginInput, String> {
    let id = input.id.trim().to_string();
    if id.is_empty() {
        return Err("请填写插件 id".to_string());
    }
    if !valid_config_plugin_id(&id) {
        return Err(format!(
            "插件 id 非法：{id:?}（小写 kebab-case 或反向域名式，如 dev.polypack.example）"
        ));
    }
    let path = validate_relative_config_path(&input.path, "插件组件路径")?;
    let sri = normalize_optional(input.sri.as_deref())
        .map(|sri| validate_sri(&sri))
        .transpose()?;
    let (signature, trust_root) =
        normalize_security(input.signature.as_deref(), input.trust_root.as_ref())?;
    Ok(AddPluginInput {
        id,
        path,
        sri,
        signature,
        trust_root,
    })
}

/// 校验并规范化成对安全字段（`signature` 与 `trust_root` 同为 `Some` 或同为 `None`）。
pub fn normalize_security(
    signature: Option<&str>,
    trust_root: Option<&TrustRootRef>,
) -> Result<(Option<String>, Option<TrustRootRef>), String> {
    let signature = normalize_optional(signature)
        .map(|sig| validate_relative_config_path(&sig, "签名文件路径"))
        .transpose()?;
    let trust_root = trust_root.map(validate_trust_root).transpose()?;
    if signature.is_some() != trust_root.is_some() {
        return Err(
            "signature 与 trust_root 必须成对配置（E_PLUGIN_0008）：签名文件相对工程根，信任根引用公钥（keyring / vault / env）"
                .to_string(),
        );
    }
    Ok((signature, trust_root))
}

fn trust_root_inline(root: &TrustRootRef) -> Value {
    let mut table = InlineTable::new();
    table.insert("name", Value::from(root.name.as_str()));
    match &root.source {
        TrustSource::Keyring => {
            table.insert("source", Value::from("keyring"));
        }
        TrustSource::Vault => {
            table.insert("source", Value::from("vault"));
        }
        TrustSource::Env(var) => {
            let mut env = InlineTable::new();
            env.insert("variable", Value::from(var.as_str()));
            let mut source = InlineTable::new();
            source.insert("env", Value::InlineTable(env));
            table.insert("source", Value::InlineTable(source));
        }
    }
    Value::InlineTable(table)
}

fn add_table(input: &AddPluginInput) -> Table {
    let mut table = Table::new();
    table.insert("id", Item::Value(Value::from(input.id.as_str())));
    table.insert("path", Item::Value(Value::from(input.path.as_str())));
    if let Some(sri) = &input.sri {
        table.insert("sri", Item::Value(Value::from(sri.as_str())));
    }
    if let Some(signature) = &input.signature {
        table.insert("signature", Item::Value(Value::from(signature.as_str())));
    }
    if let Some(root) = &input.trust_root {
        table.insert("trust_root", Item::Value(trust_root_inline(root)));
    }
    table
}

/// 新增条目将写入的 TOML 片段（同时用于写回前预览确认）。
pub fn preview_add_snippet(input: &AddPluginInput) -> Result<String, String> {
    let input = validate_add_input(input)?;
    let mut doc = DocumentMut::new();
    let mut aot = ArrayOfTables::new();
    aot.push(add_table(&input));
    doc.as_table_mut()
        .insert("plugins", Item::ArrayOfTables(aot));
    Ok(doc.to_string())
}

fn plugins_aot_mut(doc: &mut DocumentMut) -> Result<Option<&mut ArrayOfTables>, String> {
    match doc.as_table_mut().get_mut("plugins") {
        None => Ok(None),
        Some(Item::ArrayOfTables(aot)) => Ok(Some(aot)),
        Some(_) => Err("plugins 必须写成 [[plugins]] 表数组（不能是内联数组或表）".to_string()),
    }
}

fn find_index(aot: &ArrayOfTables, id: &str) -> Option<usize> {
    aot.iter()
        .position(|table| table.get("id").and_then(Item::as_str) == Some(id))
}

fn not_found(id: &str) -> String {
    format!("[[plugins]] 中未找到插件 {id}")
}

fn write_list(table: &mut Table, key: &str, items: &[String]) -> Result<(), String> {
    if items.is_empty() {
        table.remove(key);
        return Ok(());
    }
    let mut array = Array::new();
    for item in items {
        array.push(item.as_str());
    }
    set_value(table, key, Value::Array(array))
}

/// 追加一条 `[[plugins]]`；id 重复或输入非法时报错。
pub fn add_plugin(doc: &mut ProjectDoc, input: &AddPluginInput) -> Result<(), String> {
    let input = validate_add_input(input)?;
    let table = add_table(&input);
    if let Some(aot) = plugins_aot_mut(&mut doc.doc)? {
        if find_index(aot, &input.id).is_some() {
            return Err(format!("插件 {} 已存在于 [[plugins]]", input.id));
        }
        aot.push(table);
        return Ok(());
    }
    let mut aot = ArrayOfTables::new();
    aot.push(table);
    doc.doc
        .as_table_mut()
        .insert("plugins", Item::ArrayOfTables(aot));
    Ok(())
}

/// 移除指定 id 的 `[[plugins]]` 条目；最后一条移除后清掉空的 `plugins` 键。
pub fn remove_plugin(doc: &mut ProjectDoc, id: &str) -> Result<(), String> {
    let empty = {
        let Some(aot) = plugins_aot_mut(&mut doc.doc)? else {
            return Err(not_found(id));
        };
        let index = find_index(aot, id).ok_or_else(|| not_found(id))?;
        aot.remove(index);
        aot.is_empty()
    };
    if empty {
        doc.doc.as_table_mut().remove("plugins");
    }
    Ok(())
}

/// 更新指定插件的授权清单（只改 `fs_read` / `fs_write` / `net` 三个键）。
pub fn update_grants(doc: &mut ProjectDoc, id: &str, grants: &Grants) -> Result<(), String> {
    let grants = validate_grants(grants)?;
    let Some(aot) = plugins_aot_mut(&mut doc.doc)? else {
        return Err(not_found(id));
    };
    let index = find_index(aot, id).ok_or_else(|| not_found(id))?;
    let table = aot.get_mut(index).ok_or_else(|| not_found(id))?;
    write_list(table, "fs_read", &grants.fs_read)?;
    write_list(table, "fs_write", &grants.fs_write)?;
    write_list(table, "net", &grants.net)?;
    Ok(())
}

/// 更新指定插件的安全字段（`signature` / `trust_root`，必须成对）。
pub fn update_security(
    doc: &mut ProjectDoc,
    id: &str,
    signature: Option<&str>,
    trust_root: Option<&TrustRootRef>,
) -> Result<(), String> {
    let (signature, trust_root) = normalize_security(signature, trust_root)?;
    let Some(aot) = plugins_aot_mut(&mut doc.doc)? else {
        return Err(not_found(id));
    };
    let index = find_index(aot, id).ok_or_else(|| not_found(id))?;
    let table = aot.get_mut(index).ok_or_else(|| not_found(id))?;
    match &signature {
        Some(sig) => set_value(table, "signature", Value::from(sig.as_str()))?,
        None => {
            table.remove("signature");
        }
    }
    match &trust_root {
        Some(root) => set_value(table, "trust_root", trust_root_inline(root))?,
        None => {
            table.remove("trust_root");
        }
    }
    Ok(())
}

/// 读取当前文档的 `[[plugins]]`（保序解析，只读）。
pub fn plugin_entries(doc: &ProjectDoc) -> Result<Vec<PluginConfigEntry>, String> {
    super::model::parse_plugins_text(&doc.to_text())
}

/// 写回前展示的配置行差异：公共前缀/后缀之外的删除行（`-`）与新增行（`+`），保留上下文行。
///
/// 单次条目录入/修改只命中一个连续区块，前后缀裁剪足够且不引入 diff 依赖。
pub fn line_diff(before: &str, after: &str) -> String {
    let b: Vec<&str> = before.lines().collect();
    let a: Vec<&str> = after.lines().collect();
    let prefix = b.iter().zip(a.iter()).take_while(|(x, y)| x == y).count();
    let max_suffix = b.len().min(a.len()) - prefix;
    let suffix = b
        .iter()
        .rev()
        .zip(a.iter().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    if prefix == b.len() && prefix == a.len() {
        return String::new();
    }
    let mut out = Vec::new();
    if prefix > 0 {
        out.push(format!("  {}", b[prefix - 1]));
    }
    for line in &b[prefix..b.len() - suffix] {
        out.push(format!("- {line}"));
    }
    for line in &a[prefix..a.len() - suffix] {
        out.push(format!("+ {line}"));
    }
    if suffix > 0 {
        out.push(format!("  {}", a[a.len() - suffix]));
    }
    out.join("\n")
}
