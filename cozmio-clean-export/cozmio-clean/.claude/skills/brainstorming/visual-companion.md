# 可视化辅助工具指南

基于浏览器的可视化头脑风暴辅助工具，用于展示原型图、架构图与设计方案。

## 使用时机

按**单个问题**判断，而非整个会话。判断标准：**用户看图是否比看文字更容易理解？**

**使用浏览器**（内容本身为视觉类时）：

- **UI原型**——线框图、布局、导航结构、组件设计
- **架构图**——系统组件、数据流、关系图
- **视觉并排对比**——两种布局、两套配色、两种设计方向
- **设计细节优化**——涉及观感、间距、视觉层级的问题
- **空间关系**——状态机、流程图、实体关系图

**使用终端**（内容为文本或表格类时）：

- **需求与范围问题**——“X指什么？”“哪些功能在范围内？”
- **概念类方案选择**——在文字描述的多种方案中做选择
- **优缺点清单**——优劣对比、对比表格
- **技术决策**——API设计、数据建模、架构方案选型
- **澄清问题**——答案为文字描述、而非视觉偏好类内容

涉及UI的问题**不一定**是视觉问题。
“你想要哪种引导流程？”属于概念类问题——用终端。
“哪种引导布局更合适？”属于视觉问题——用浏览器。

## 工作原理

服务器监听目录中的HTML文件，并将最新文件展示到浏览器。你将HTML内容写入`screen_dir`，用户在浏览器中查看并可点击选择选项。选择结果会记录到`state_dir/events`，你在下一轮对话中读取。

**内容片段 vs 完整文档**：
如果HTML文件以`<!DOCTYPE`或`<html`开头，服务器原样返回（仅注入辅助脚本）。否则，服务器会自动将内容包裹进框架模板——添加头部、主题样式、选择指示器与全部交互逻辑。
**默认只写内容片段**。仅在需要完全控制页面时才编写完整文档。

## 启动会话

```bash
# 启动带持久化的服务（原型图保存至项目）
scripts/start-server.sh --project-dir /path/to/project

# 返回结果示例：
# {"type":"server-started","port":52341,"url":"http://localhost:52341",
#  "screen_dir":"/path/to/project/.superpowers/brainstorm/12345-1706000000/content",
#  "state_dir":"/path/to/project/.superpowers/brainstorm/12345-1706000000/state"}
```

保存返回结果中的`screen_dir`与`state_dir`，并告知用户打开对应URL。

**获取连接信息**：
服务器会将启动信息JSON写入`$STATE_DIR/server-info`。若后台启动未捕获输出，可读取该文件获取URL与端口。使用`--project-dir`时，在`<project>/.superpowers/brainstorm/`下查找会话目录。

**注意**：
传入项目根目录作为`--project-dir`，使原型图持久保存在`.superpowers/brainstorm/`，服务重启后不丢失。否则文件会存入`/tmp`并被自动清理。提醒用户若未设置，需将`.superpowers/`加入`.gitignore`。

## 各平台启动服务

**Claude Code（macOS / Linux）**：

```bash
# 默认模式即可，脚本自动后台运行服务
scripts/start-server.sh --project-dir /path/to/project
```

**Claude Code（Windows）**：

```bash
# Windows会自动检测并使用前台模式，会阻塞工具调用
# 在Bash工具调用中设置 run_in_background: true，使服务跨对话轮次保持运行
scripts/start-server.sh --project-dir /path/to/project
```

通过Bash工具调用时，设置`run_in_background: true`，下一轮读取`$STATE_DIR/server-info`获取URL与端口。

**Codex**：

```bash
# Codex会回收后台进程，脚本自动检测CODEX_CI并切换为前台模式
# 直接正常运行即可，无需额外参数
scripts/start-server.sh --project-dir /path/to/project
```

**Gemini CLI**：

```bash
# 使用 --foreground，并在Shell工具调用中设置 is_background: true
# 使进程跨轮次保持运行
scripts/start-server.sh --project-dir /path/to/project --foreground
```

**其他环境**：
服务必须在后台持续运行跨对话轮次。若环境会回收脱离进程，使用`--foreground`并通过平台后台执行机制启动命令。

若浏览器无法访问URL（远程/容器环境常见），绑定非回环地址：

```bash
scripts/start-server.sh \
  --project-dir /path/to/project \
  --host 0.0.0.0 \
  --url-host localhost
```

使用`--url-host`控制返回URL中显示的主机名。

## 执行流程

1. **检查服务状态**，然后向`screen_dir`新建文件写入HTML：
   - 每次写入前检查`$STATE_DIR/server-info`是否存在。若不存在（或存在`$STATE_DIR/server-stopped`），说明服务已关闭——需用`start-server.sh`重启。服务闲置30分钟后自动退出。
   - 使用语义化文件名：`platform.html`、`visual-style.html`、`layout.html`
   - **禁止复用文件名**，每个页面使用全新文件
   - 使用写入工具，**禁止使用cat/内联文档**（会在终端输出冗余信息）
   - 服务器自动展示最新文件

2. **告知用户预期内容并结束本轮**：
   - 每一步都提醒URL（不只是首次）
   - 简要文字说明页面内容（如“展示首页3种布局方案”）
   - 请用户在终端回复：“查看后告诉我你的想法，可点击选择方案。”

3. **下一轮对话**（用户在终端回复后）：
   - 若存在`$STATE_DIR/events`，读取其中用户浏览器交互数据（点击、选择），格式为JSON行
   - 结合用户终端文字，综合完整反馈
   - 终端消息为主要反馈；`state_dir/events`提供结构化交互数据

4. **迭代或推进**：若反馈需要修改当前页面，写入新版本文件（如`layout-v2.html`）。当前步骤确认通过后再进入下一个问题。

5. **切回终端时清空页面**：若下一步无需浏览器（如澄清问题、方案讨论），推送等待页面清除旧内容：

   ```html
   <!-- 文件名：waiting.html（或 waiting-2.html 等） -->
   <div
     style="display:flex;align-items:center;justify-content:center;min-height:60vh"
   >
     <p class="subtitle">正在终端继续对话...</p>
   </div>
   ```

   避免用户盯着已确定的方案页面。后续出现视觉问题时，照常推送新内容文件即可。

6. 重复以上步骤直至完成。

## 编写内容片段

只需编写页面内部内容，服务器会自动套入框架模板（头部、主题样式、选择器、全部交互逻辑）。

**最简示例**：

```html
<h2>哪种布局效果更好？</h2>
<p class="subtitle">兼顾可读性与视觉层级</p>

<div class="options">
  <div class="option" data-choice="a" onclick="toggleSelect(this)">
    <div class="letter">A</div>
    <div class="content">
      <h3>单列布局</h3>
      <p>简洁、聚焦的阅读体验</p>
    </div>
  </div>
  <div class="option" data-choice="b" onclick="toggleSelect(this)">
    <div class="letter">B</div>
    <div class="content">
      <h3>双列布局</h3>
      <p>侧边栏导航 + 主内容区</p>
    </div>
  </div>
</div>
```

无需`<html>`、CSS或`<script>`标签，服务器会自动提供。

## 可用CSS类

框架模板提供以下样式类：

### 选项（A/B/C 选择）

```html
<div class="options">
  <div class="option" data-choice="a" onclick="toggleSelect(this)">
    <div class="letter">A</div>
    <div class="content">
      <h3>标题</h3>
      <p>描述</p>
    </div>
  </div>
</div>
```

**多选**：在容器添加`data-multiselect`，支持多选，点击切换选中状态，指示器显示数量。

```html
<div class="options" data-multiselect>
  <!-- 结构同上，支持多选/取消多选 -->
</div>
```

### 卡片（视觉设计）

```html
<div class="cards">
  <div class="card" data-choice="design1" onclick="toggleSelect(this)">
    <div class="card-image"><!-- 原型内容 --></div>
    <div class="card-body">
      <h3>名称</h3>
      <p>描述</p>
    </div>
  </div>
</div>
```

### 原型容器

```html
<div class="mockup">
  <div class="mockup-header">预览：控制台布局</div>
  <div class="mockup-body"><!-- 原型HTML --></div>
</div>
```

### 分栏视图（左右对比）

```html
<div class="split">
  <div class="mockup"><!-- 左侧 --></div>
  <div class="mockup"><!-- 右侧 --></div>
</div>
```

### 优缺点

```html
<div class="pros-cons">
  <div class="pros">
    <h4>优点</h4>
    <ul>
      <li>优势</li>
    </ul>
  </div>
  <div class="cons">
    <h4>缺点</h4>
    <ul>
      <li>不足</li>
    </ul>
  </div>
</div>
```

### 线框基础元素

```html
<div class="mock-nav">Logo | 首页 | 关于 | 联系我们</div>
<div style="display: flex;">
  <div class="mock-sidebar">导航栏</div>
  <div class="mock-content">主内容区</div>
</div>
<button class="mock-button">操作按钮</button>
<input class="mock-input" placeholder="输入框" />
<div class="placeholder">占位区域</div>
```

### 排版与区块

- `h2`——页面标题
- `h3`——章节标题
- `.subtitle`——标题下方次要文字
- `.section`——带底部边距的内容块
- `.label`——小型大写标签文字

## 浏览器事件格式

用户在浏览器点击选项时，交互记录会写入`$STATE_DIR/events`（每行一个JSON对象）。推送新页面时文件自动清空。

```jsonl
{"type":"click","choice":"a","text":"选项A - 简洁布局","timestamp":1706000101}
{"type":"click","choice":"c","text":"选项C - 复杂网格","timestamp":1706000108}
{"type":"click","choice":"b","text":"选项B - 混合模式","timestamp":1706000115}
```

完整事件流可体现用户探索路径——可能多次点击后才确定。最后一次`choice`通常为最终选择，点击模式也能反映犹豫或偏好，可进一步询问。

若`$STATE_DIR/events`不存在，说明用户未操作浏览器，仅使用终端文字即可。

## 设计技巧

- **保真度匹配问题**：布局用线框图，细节优化用高保真设计
- **每页说明问题**：如“哪种布局更专业？”而非仅“选一个”
- **先迭代再推进**：反馈需修改则输出新版本
- **每页最多2–4个选项**
- **关键场景用真实内容**：摄影类作品使用真实图片，占位内容会掩盖设计问题
- **保持原型简洁**：聚焦布局与结构，而非像素级完美

## 文件命名

- 使用语义化名称：`platform.html`、`visual-style.html`、`layout.html`
- 禁止复用文件名，每个页面必须新建文件
- 迭代版本添加后缀：`layout-v2.html`、`layout-v3.html`
- 服务器按修改时间展示最新文件

## 清理服务

```bash
scripts/stop-server.sh $SESSION_DIR
```

若会话使用`--project-dir`，原型文件会保留在`.superpowers/brainstorm/`供后续查阅。仅`/tmp`下的会话在停止时删除。

## 参考资料

- 框架模板（样式参考）：`scripts/frame-template.html`
- 客户端辅助脚本：`scripts/helper.js`
