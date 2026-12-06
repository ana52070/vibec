//! 结构层数据模型：全部由静态解析得到，不持久化，每次实时计算。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallSite {
    pub name: String,
    pub line: u32,
    pub args: Vec<String>,
    pub is_method: bool,
}

/// 无法静态确定目标的间接调用点（如函数指针、成员回调、函数表分派）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndirectCall {
    /// 调用代码片段（单行摘要）
    pub text: String,
    /// 1-based 行号
    pub line: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Function {
    /// 稳定 ID：`相对路径#限定名`，重载时追加 `~2`、`~3`
    pub id: String,
    /// 短名，如 `processFrame`
    pub name: String,
    /// 限定名，如 `ScanController::processFrame`
    pub qual: String,
    /// 所属类（若是成员函数）
    pub class: Option<String>,
    /// 相对项目根目录的路径，正斜杠
    pub file: String,
    /// 模块 = 文件所在目录
    pub module: String,
    /// 1-based 起止行
    pub line: u32,
    pub end_line: u32,
    /// 函数头（到 `{` 之前），已压成一行
    pub signature: String,
    /// 函数体规范化后的哈希（忽略空白和注释）
    pub hash: String,
    /// 函数体内含常驻循环（while(true)/for(;;)/while(running_)）
    pub is_loop: bool,
    /// 被 std::thread / async 等作为入口启动
    pub thread_entry: bool,
    /// 用到的本类成员变量
    pub fields: Vec<String>,
    /// 用到的全局变量（C 程序里线程之间多靠它交换数据）
    #[serde(default)]
    pub globals: Vec<String>,
    /// 写入的全局变量/成员（其余用到的视为只读）
    #[serde(default)]
    pub writes: Vec<String>,
    /// 未解析到工程内的外部/库 API 调用名（有序去重）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extern_calls: Vec<String>,
    /// 函数体内的全部原始调用点（含行号与参数文本，不持久化也不序列化）
    #[serde(skip)]
    pub call_sites: Vec<CallSite>,
    /// 无法静态确定目标的间接调用点
    #[serde(default)]
    pub indirect: Vec<IndirectCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Global {
    pub name: String,
    pub ty: String,
    pub file: String,
    pub line: u32,
    /// const 全局量只读，不算线程间数据通道
    pub is_const: bool,
    /// 声明文本规范化哈希（忽略空白与注释，用于依赖过期检测）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub decl_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    /// 直接调用
    Call,
    /// 启动线程 / 异步任务
    Spawn,
    /// 两个线程通过同一个同步对象（队列、条件变量、锁、原子量）交互
    Shared,
    /// AI 推断的数据流（来自 .vibec/annotations.json）
    Flow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// true = 启发式/AI 推断，画布上用虚线
    pub inferred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: String,
    pub ty: String,
    /// 类型是否为同步原语或跨线程容器
    pub sync: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassInfo {
    pub name: String,
    pub file: String,
    pub line: u32,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Graph {
    pub root: String,
    pub files: Vec<String>,
    pub functions: Vec<Function>,
    pub classes: Vec<ClassInfo>,
    #[serde(default)]
    pub globals: Vec<Global>,
    /// 仅 call / spawn 边（解析所得）
    pub edges: Vec<Edge>,
    /// 工程中收集到的 include/import 路径（有序去重，供规则包判定适用范围，不序列化）
    #[serde(skip)]
    pub includes: Vec<String>,
}
