---
name: karpathy-supply-chain-hygiene
description: '将严格的安全卫生应用于软件项目——审计依赖、检测风险、最小化攻击面。当用户想要审计项目依赖、担心供应链攻击、想要设置安全依赖管理、需要审查 requirements.txt 或 package.json，或说"依赖审计"、"供应链风险"、"检查包"、"安全依赖"、"固定版本"、"检查 pypi"时使用此技能。基于 Karpathy 28k 赞的 litellm 供应链帖子。'
disable-model-invocation: false
user-invocable: true
related_skills:
  - karpathy-minimalism
  - karpathy-agentic-engineering
  - karpathy-vibe-to-agentic
  - karpathy-understanding-first
---

# 技能 11：供应链安全卫生

> 来源：https://x.com/karpathy/status/2036487306585268612
> "软件恐怖：litellm PyPI 供应链攻击" — ~28k 赞

## 核心原则

**每个依赖都是你没有建造的门，由你不认识的人维护。**

Karpathy 标记的 litellm 事件：一个广泛使用的 LLM 库通过其传递依赖被攻陷。如果你的项目拉入了 litellm，你就暴露了——而且你可能直到为时已晚才知道 litellm 在你的栈中。

Karpathy 的回应：最小化依赖，优先简单实现，审计一切。

## 完整依赖审计

在部署前或任何依赖更新后为任何项目运行：

```
为这个项目执行完整的供应链安全审计。

依赖文件内容：
[粘贴 requirements.txt / package.json / Gemfile / go.mod]

对于每个直接依赖，分析：
1. 维护者健康：单一维护者？最后提交？GitHub 星数？
2. 传递深度：它拉入多少包？
3. 安装时代码执行：它在安装时运行任意代码吗？
4. 导入时网络调用：导入会触发出站连接吗？
5. 版本固定：我们使用精确版本还是范围？

每个包的风险评估：
- 高风险：（列出标准）
- 中风险：（列出标准）
- 低风险：（列出标准）

优先行动：[先修什么]
```

## 5 分钟安装前检查

在添加任何新包之前：

```
安全预检：[包名] v[版本]

1. PyPI/npm 统计：周下载量？知名？成熟？
2. GitHub：https://github.com/[owner/repo] — 星数、最后提交、开放问题？
3. 传递依赖：运行 `pip show [package]` 或 `npm ls [package]` — 多深？
4. setup.py / postinstall：它在安装时运行代码吗？
5. 导入时行为：`import [package]` 实际做什么？

风险判定：安全 / 进一步验证 / 避免
替代方案：如果有风险，我能用什么代替或自己实现？
```

## Requirements 文件加固

将松散的 requirements 文件转换为固定、经过审计的版本：

```
加固这个 requirements.txt / package.json 以确保生产安全。

当前文件：
[粘贴文件]

输出新版本：
1. 将所有包固定到精确版本（== 不是 ~=）
2. 为每个包添加注释：它用于什么，为什么需要
3. 标记任何可以轻松消除的包
4. 按类别分组：核心 / 开发 / 测试
5. 添加头部注释：最后审计日期、总依赖数、要运行的审计命令

另外：我应该运行什么命令来检查已知漏洞？
```

## 最小依赖哲学

对于你即将通过包添加的每个功能：

```
我即将添加 [包] 来解决 [问题]。

在此之前：帮我评估是否应该自己实现这个。

我需要的功能：[具体功能/能力]

这能用以下方式实现吗：
- 仅 Python stdlib（< 50 行）？是/否
- 一个我可以内联粘贴的简单函数？是/否

如果任一为是：写我需要的最小实现。
如果都否：确认包是正确的选择，并建议最安全的导入方式。
```

## 容器化 + 隔离模板

对于任何拉入外部依赖的项目：

```dockerfile
# Dockerfile 模板 — 最小、经过审计、隔离
FROM python:3.11-slim  # 固定精确基础镜像

# 创建非 root 用户
RUN useradd -m -u 1000 appuser

WORKDIR /app

# 只复制 requirements（层缓存）
COPY requirements.txt .

# 带哈希验证安装
RUN pip install --no-cache-dir --require-hashes -r requirements.txt

# 复制应用代码
COPY --chown=appuser:appuser . .

USER appuser

CMD ["python", "app.py"]
```

```
# 带哈希的 requirements.txt（用 pip-compile --generate-hashes 生成）
requests==2.31.0 \
    --hash=sha256:58cd2187423839823... \
    --hash=sha256:942c5a758f98d79...
```

## 事件响应清单

如果你发现供应链攻陷：

```markdown
立即（1 小时内）：
- [ ] 识别：哪个包的哪个版本被攻陷？
- [ ] 检查：这个版本在我们的 requirements.txt / lock 文件中吗？
- [ ] 检查：这个版本安装在任何运行的服务中吗？
- [ ] 隔离：如果凭据可能暴露，将受影响的服务下线

短期（24 小时内）：
- [ ] 轮换：在受影响环境中运行的任何凭据、令牌、API 密钥
- [ ] 审计：可能访问/泄露了什么数据？
- [ ] 更新：固定到安全版本或移除包
- [ ] 扫描：检查所有其他包是否有类似问题

长期：
- [ ] 添加自动扫描（pip-audit、npm audit、Dependabot）
- [ ] 为关键项目实现哈希固定
- [ ] 考虑：我们能完全消除这个依赖吗？
```

## 扫描命令参考

```bash
# Python
pip-audit                           # 检查已知漏洞
pip freeze | pip-audit --stdin      # 审计已安装包
safety check                        # 替代扫描器

# Node.js  
npm audit
npm audit fix                       # 安全时自动修复

# 检查传递依赖
pip show [package]                  # 查看直接依赖
pip-tree [package]                  # 查看完整树

# 生成哈希 requirements
pip-compile --generate-hashes requirements.in
```

## 工作流

**属于工作流 A：从想法到上线（第4步）**

| 位置 | 上游 | 下游 |
|------|------|------|
| 第4步（安全检查） | karpathy-minimalism（瘦身后） | karpathy-vibe-to-agentic（最终收尾） |

完整链路：idea-files → agentic-engineering → minimalism → supply-chain-hygiene → vibe-to-agentic

## 提示词契约

```text
在我安装之前审计这个依赖：<包名> v<版本>。产出：1) 传递依赖计数和树，2) 维护者活动（最后提交、bus factor），3) 已知 CVE 或安全公告，4) 任何 postinstall 钩子或导入时网络调用，5) 更安全的最小替代方案（或"自己实现需 N 行"），6) 如果批准则提供固定安装命令。风险评分：低/中/高。建议：使用/避免/自己实现。
```

## 验证清单

- [ ] 所有依赖都有 pinned version（==，不是 >=）
- [ ] 已检查 transitive dependency 数量
- [ ] 无 postinstall hook 或已审查其内容
- [ ] 单一维护者的包已标记风险
- [ ] 对高风险依赖提供了自实现替代方案
- [ ] lockfile（requirements.txt / package-lock.json）已提交到 repo
