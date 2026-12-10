# Runnel

[English and build instructions](README.md)

Runnel 是一个 Windows 桌面工具。看到有用的文字、截图或文件时，先把它们收进同一个地方。等你准备好提问，再挑选素材、写下这次的任务，一起交给自己常用的 AI。

[下载 Windows x64 预览版](https://github.com/Triwood-79/runnel/releases) · [反馈问题](https://github.com/Triwood-79/runnel/issues/new/choose)

## 安装

1. 打开下载页，下载 `Runnel_0.1.1_x64-setup.exe` 和 `SHA256SUMS.txt`。下载安装包无需登录 GitHub。
2. 如需核对下载内容，在 PowerShell 运行 `Get-FileHash .\Runnel_0.1.1_x64-setup.exe -Algorithm SHA256`，与 `SHA256SUMS.txt` 比较。
3. 这是未签名的预览版，Windows 可能显示 SmartScreen 提示。安装时如果缺少 Microsoft WebView2，安装程序需要联网补装。

## 第一次用

- 选中文字后按 `Alt+Shift+A`，预览并确认收集。按 `Ctrl` 加 Esc 下方的反引号键截取区域。按 `Alt+Shift+N` 记一条快记。
- 在收集箱勾选几条素材，创建批次，写一句你想让 AI 帮你做什么。
- 点「复制给 AI」，粘贴进你常用的聊天 AI。有附件时，`context.md` 保存完整文字。发送前确认附件齐全，缺少的文件可以从批次文件夹手动添加。

Runnel 将素材保存在本机。发送前由你决定交给哪个 AI。关闭窗口后软件会留在托盘，托盘菜单可以退出。默认卸载保留本地素材。

## 反馈

请注明版本、Windows 版本、操作步骤，以及实际发生了什么。请用合成材料复现，提交前遮住个人文件路径、聊天内容和账户信息。公开反馈需要登录 GitHub。


## 开源许可

Runnel 源码可按 [MIT](LICENSE-MIT) 或 [Apache 2.0](LICENSE-APACHE) 许可使用。第三方组件适用各自的许可。
