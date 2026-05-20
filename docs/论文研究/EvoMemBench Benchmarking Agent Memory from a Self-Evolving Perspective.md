我建议你**看原文，但不要全文硬啃**。

你现在不是研究员，你看论文的目标不是“把每一句都懂”，而是抓住：

> 这篇论文有没有改变 COZMIO 的判断？
> 它是在证明你的方向，还是在证明你会被替代？

所以第一篇 **ProAgentBench**，你值得看原文的只有几块：**Abstract、Introduction、Problem Definition、Dataset、6.4/6.5/6.6、Ethics**。其他公式、表格、实验细节，可以先不看。它的核心已经很明确：主动 AI 的关键是判断 **When to Assist / How to Assist**，并且依赖用户求助前的真实行为上下文。论文页面显示它是 2026 年 2 月提交、2 月 9 日修订的 arXiv 论文。([arXiv][1])

## 第二篇讲什么？

我前面列表里的第二篇是：

**EvoMemBench: Benchmarking Agent Memory from a Self-Evolving Perspective**

它是 2026 年 5 月 18 日提交到 arXiv 的新论文。它研究的不是“AI 什么时候主动帮你”，而是另一个问题：

> Agent 的记忆系统，到底能不能随着任务经验不断进化？

arXiv 摘要里说，现有 agent benchmark 主要评估 reasoning、planning、execution，但 **memory** 也很重要，因为 agent 需要长期存储、更新、检索信息。作者提出 EvoMemBench，用两个维度评测 agent memory：一是记忆范围，分为 **in-episode** 和 **cross-episode**；二是记忆内容，分为 **knowledge-oriented** 和 **execution-oriented**。他们还比较了 15 种代表性记忆方法和强 long-context baseline。([arXiv][2])

翻译成你能理解的话：

第一篇 ProAgentBench 问的是：

> AI 什么时候该进入现场？进入现场后该帮什么？

第二篇 EvoMemBench 问的是：

> AI 过去经历过的任务，能不能变成下一次更好的判断和行动？

这两篇刚好是 COZMIO 的两个核心问题。

## 第二篇最重要的发现

这篇论文最值得你注意的不是 benchmark 名字，而是它的结论。

它说：当前 memory system 还远远不是通用解法；强 long-context baseline 仍然很有竞争力；memory 在当前上下文不够、任务更困难时最有用；没有任何一种 memory form 能在所有场景都稳定有效。检索式方法在知识密集任务里仍然强，而 procedural / long-term memory 更适合执行型任务，但前提是存下来的经验和任务结构匹配。([arXiv][2])

这句话对你非常关键。

因为它不是在说：

> 有 memory 就一定更强。

它其实在说：

> 乱做 memory 没用。
> memory 只有在它能匹配任务结构、帮助下一步执行时，才有价值。

## 对 COZMIO 的真正启发

这篇论文会直接挑战你之前可能想讲的“长期记忆”。

因为如果你只是说：

> COZMIO 让 AI 拥有长期记忆。

那很危险。原因是：

**第一，long-context 本身已经很强。**
论文明确说 strong long-context baseline 仍然很有竞争力。也就是说，未来模型上下文越来越长之后，很多“记住历史”的需求可能会被模型原生吃掉。([arXiv][2])

**第二，RAG 式记忆不够性感。**
如果你的记忆只是“保存历史、需要时检索”，那它会变成基础能力，不是壁垒。

**第三，真正有价值的是 execution-oriented memory。**
也就是：系统不只是记住发生过什么，而是记住“上次这个状态下怎么推进过、哪里失败过、什么方式有效、下次应该怎么做”。

这和你项目最应该走的方向很接近：

> COZMIO 不是让 AI 记住过去，而是让 AI 从连续状态里形成可复用的任务经验。

## 我对这篇的判断

这篇值得看，但优先级略低于 ProAgentBench。

原因是：

ProAgentBench 更贴你的产品入口：**主动介入、真实用户状态、什么时候帮、怎么帮**。
EvoMemBench 更贴你的底层能力：**记忆怎么组织、经验怎么演化、哪些记忆真的有用**。

所以阅读顺序应该是：

> 先读 ProAgentBench，确认“主动 AI”的产品问题。
> 再读 EvoMemBench，确认“记忆系统”的技术边界和替代风险。

## 你可以直接记住这组判断

第一篇给你的母句是：

> 主动不是弹窗，而是判断什么时候进入现场，以及进入现场后推进什么。

第二篇给你的母句是：

> 记忆不是保存历史，而是让 AI 把过去的状态和行动变成下一次更好的判断。

这两句话合在一起，才像 COZMIO 的方向：

> COZMIO 要做的不是一个会记事、会提醒的 AI，而是一个能理解连续状态，并从状态变化中积累任务经验的系统。

[1]: https://arxiv.org/abs/2602.04482 "[2602.04482] ProAgentBench: Evaluating LLM Agents for Proactive Assistance with Real-World Data"
[2]: https://arxiv.org/abs/2605.18421 "[2605.18421] EvoMemBench: Benchmarking Agent Memory from a Self-Evolving Perspective"
