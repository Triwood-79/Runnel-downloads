use crate::{Error, Result, Store};
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub body: String,
    pub name_zh: String,
    pub body_zh: String,
    pub builtin: bool,
}
pub(crate) fn seed(tx: &Transaction<'_>) -> Result<()> {
    for (sort, (id, name, body, name_zh, body_zh)) in [
        ("organize", "Organize", "Organize these items: group related ones, merge duplicates, and produce a clean structured summary. Keep my notes' intent.", "整理汇总", "整理这批素材：相关的归类，重复的合并，输出结构清晰的汇总，保留我备注里的意图。"),
        ("shortlist", "Build a shortlist", "Build a shortlist from these items: compare options, list pros/cons, and recommend what deserves follow-up.", "候选清单", "从这批素材里做候选清单：比较各选项，列出优缺点，推荐值得跟进的。"),
        ("verify", "Check facts", "Fact-check time-sensitive or doubtful claims in these items (prices, dates, availability, policies). Mark each as confirmed, outdated, or unverifiable, with sources.", "核实信息", "核实这批素材中有时效性或存疑的信息（价格、日期、开放情况、政策），逐条标注已确认 / 已过时 / 无法核实，并给出来源。"),
        ("actions", "Extract actions", "Extract action items, open questions, and things I need to decide from these items.", "提取待办", "从这批素材里提取待办、待确认问题和需要我做的决定。"),
        ("free", "Write your own", "", "自由填写", ""),
    ].into_iter().enumerate() {
        tx.execute("INSERT INTO templates(id,name,body,builtin,sort,name_zh,body_zh) VALUES(?1,?2,?3,1,?4,?5,?6)", params![id,name,body,sort as i64,name_zh,body_zh])?;
    }
    Ok(())
}
impl Store {
    pub fn templates(&self) -> Result<Vec<Template>> {
        let mut q = self.connection.prepare(
            "SELECT id,name,body,name_zh,body_zh,builtin FROM templates ORDER BY sort,id",
        )?;
        Ok(q.query_map([], |r| {
            Ok(Template {
                id: r.get(0)?,
                name: r.get(1)?,
                body: r.get(2)?,
                name_zh: r.get(3)?,
                body_zh: r.get(4)?,
                builtin: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?)
    }
    pub fn save_template(&mut self, id: Option<&str>, name: &str, body: &str) -> Result<String> {
        if name.trim().is_empty() || name.chars().count() > 120 || body.len() > 1024 * 1024 {
            return Err(Error::InvalidSetting);
        }
        let id = id
            .map(str::to_owned)
            .unwrap_or_else(|| ulid::Ulid::new().to_string());
        let tx = self.connection.transaction()?;
        if tx.execute(
            "UPDATE templates SET name=?2,body=?3,name_zh='',body_zh='',builtin=0 WHERE id=?1",
            params![id, name.trim(), body],
        )? == 0
        {
            tx.execute("INSERT INTO templates(id,name,body,builtin,sort) VALUES(?1,?2,?3,0,COALESCE((SELECT MAX(sort)+1 FROM templates),0))",params![id,name.trim(),body])?;
        }
        tx.commit()?;
        Ok(id)
    }
    pub fn delete_template(&mut self, id: &str) -> Result<()> {
        self.connection
            .execute("DELETE FROM templates WHERE id=?1", [id])?;
        Ok(())
    }
}
