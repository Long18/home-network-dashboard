//! Router reads go through one adapter choice: Huawei, OpenWrt, or Demo.
//! Commands still lock the matching backend. The collector uses the same choice.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouterAdapter {
    None,
    Demo,
    Huawei,
    OpenWrt,
}
