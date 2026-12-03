# 贡献指南

## 开发流程

1. Fork 或克隆仓库
2. 新建分支：`git checkout -b feat/xxx` 或 `fix/xxx`
3. 修改后按 [AI_GUIDE.md](../AI_GUIDE.md#改完必跑的自检) 跑一遍自检
4. 提交，PR 描述里说明改了什么、为什么、自检结果

## 约定

### 界面

桌面端的任何界面改动，都要先指出它对应网页版 `web/index.html` 的哪个元素。如果网页版也需要改，先改网页版，再同步到桌面端。

颜色、圆角、间距、字号不要自己定，从网页版 CSS 里抄。

### 提交信息

```
<类型>: <一句话说明>

类型：feat / fix / docs / style / refactor / build
示例：fix: 抽屉在骨架屏切换到真实数据时定位错误
```

### 不要提交

- `target/`、`*.exe`、`*.zip`（`.gitignore` 已排除，但请确认）
- 任何含令牌的文件
- 临时截图、日志

## AI 协作

本项目欢迎用 AI 助手开发，无论是人类 + AI 还是 AI Agent 直接提交。要求：

- 开始前读 [AI_GUIDE.md](../AI_GUIDE.md)，尤其是「已踩过的坑」
- 提交说明里注明哪些部分是 AI 生成的（可选，但有助于 review）
- AI 生成的代码同样要通过自检，不接受「我觉得应该能跑」

## 发布 Release

1. 更新 `client/Cargo.toml` 和 `installer/Cargo.toml` 的 `version`
2. 构建 client → 构建 installer
3. 打包绿色版 zip：`oss-radar.exe` + `使用说明.txt` + 空 `data/`
4. 在 GitHub Releases 上传安装包和绿色版 zip，附更新说明

## 问题反馈

提 Issue 时请附：

- 操作系统版本
- 复现步骤
- 如果是界面问题，截图
- 如果是搜索问题，搜索词和两个平台的令牌配置状态（**不要贴令牌本身**）
