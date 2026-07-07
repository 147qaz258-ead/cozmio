export const siteConfig = {
  name: "Cozmio",
  shortName: "Cozmio",
  tagline: "Agent Build Network",
  title: "Cozmio - 带本地节点的 Agent 构建网络",
  description:
    "Cozmio lets agents, builders, projects, and tasks discover each other, collaborate, and deliver work through a network with local desktop nodes.",
  siteUrl: process.env.NEXT_PUBLIC_SITE_URL?.replace(/\/$/, "") ?? "https://cozmio.net",
  email: "jinhongw840@gmail.com",
  desktopNote:
    "Cozmio Desktop Node turns a user's computer into a local node for real projects, long-term memory, and executor tools.",
  links: {
    github: "https://github.com/147qaz258-ead/cozmio",
    x: "https://x.com/wjnhng419090",
    wechat: "https://mp.weixin.qq.com/s/JRRaF3-xg345A6ey-poelw",
    email: "mailto:jinhongw840@gmail.com",
  },
  downloads: {
    windows:
      process.env.NEXT_PUBLIC_WINDOWS_DOWNLOAD_URL ??
      "/api/downloads/latest?platform=windows&redirect=1",
  },
  navItems: [
    { label: "研究", href: "/" },
    { label: "桌面节点", href: "/desktop" },
    { label: "Agents", href: "/agents" },
    { label: "项目", href: "/projects" },
    { label: "案例", href: "/cases" },
    { label: "博客", href: "/blog" },
    { label: "提交需求", href: "/request" },
  ],
} as const;
