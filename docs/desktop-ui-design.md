# Sufe 桌面界面：暖色、柔和、简约

这份说明对应 2026 年 12 月的界面改版，写给之后要改界面的人：颜色和圆角从哪里取，logo 怎么换，地图怎么画，哪些功能被收起来了。

## 一种材质，三档圆角

界面只有一种材质：米色底上的暖白卡片，靠一层很淡的暖色阴影分层，不画边框。所有颜色、阴影和圆角都是 [主题变量](../desktop/src/styles/design.css) 里的变量，页面里不要再写颜色值。

| 用途 | 变量 | 说明 |
| --- | --- | --- |
| 页面底、侧栏、卡片、凹陷区 | `--bg` `--side` `--surface` `--sunken` | 由深到浅只有这四层 |
| 正文、次要文字 | `--text` `--muted` | 在四层底色上对比度都不低于 4.5:1 |
| 装饰性图标 | `--faint` | 对比度不够正文标准，只能用在图标上 |
| 强调色（文字、图标、焦点框） | `--primary` | 深珊瑚色，可以当文字用 |
| 强调色（填充） | `--accent` | 亮珊瑚色。白字压在上面只有 2.6:1，所以**主按钮用杏色渐变配深棕字**（`.button.primary`），不要用白字 |
| 状态 | `--green` `--warning` `--red` `--sky` 和各自的 `-soft` | 深色当文字，`-soft` 当底 |
| 圆角 | `--r-lg` `--r-md` `--r-sm` | 24 / 16 / 12，卡片、内嵌块、控件各用一档 |

浅色和深色主题共用同一套变量名，深色主题的取值在同一个文件的 `:root[data-theme="dark"]` 里。拉丁字母和数字用 Plus Jakarta Sans，品牌字样用 Nunito，中文用系统字体。

## Logo

Logo 是「暖流」：暖色圆角方块上一笔写成的字母 S，尾端渐淡。它只有一个来源：[brand/mark.ts](../desktop/src/brand/mark.ts)。侧栏和登录页通过 [BrandMark 组件](../desktop/src/components/BrandMark.vue) 画它；应用图标、托盘图标和网页图标由脚本从同一份图形生成。改了图形之后在 `desktop/` 里执行：

```bash
node --experimental-strip-types scripts/brand-icons.mjs
```

它会重写 `brand/app-icon.svg`、`public/favicon.svg` 和 `src-tauri/icons/` 下的全部尺寸。Android 和 iOS 原生工程里的图标不在这个脚本的范围内。

## 地图

首页的地图由 [NodeMap 组件](../desktop/src/components/NodeMap.vue) 提供，底下是 MapLibre GL JS（[场景代码](../desktop/src/components/map/nodeMap.ts)）。

- **数据随应用打包，不联网。** 海岸线来自 Natural Earth（经 world-atlas 的 `land-50m`），断网、被墙、还没连接时地图都一样。没有国界和国名：地图只回答「线路在哪」。
- **位置是按线路名称推断的。** [地区匹配](../desktop/src/utils/geo.ts) 从「日本 · 东京 01」这样的名称里认出地点，同一地点的线路合成一个圆点。点圆点会选中那里延迟最低的一条线路。
- **没有 WebGL 时自动退回静态地图。** 少数 Linux 显卡驱动下网页视图不提供 WebGL，这时改用 [StaticMap](../desktop/src/components/map/StaticMap.vue) 画同一批圆点，不能拖动缩放，但仍可点选。
- 跨越日期变更线的海岸线要先把经度「展开」再交给地图，否则会出现横穿全图的线。`nodeMap.ts` 和 `StaticMap.vue` 里各有一处 `unwrap`。

## 导航和被收起来的功能

侧栏只有日常要用的页面：首页、节点、套餐、订单、分流规则、账户、帮助（后三项按面板开关显示）。设置、公告、主题、退出是侧栏底部的一排图标。连接状态固定显示在侧栏底部，所以在任何页面都能看到是否已连接；窄窗口下侧栏收成抽屉，状态移到顶栏。

- **连接监控**和**快速跳转（Ctrl+K）**已删除。
- **运行日志**和**网络检测**收进「设置 › 诊断」。日志页的地址仍是 `/logs`，托盘菜单和报错提示里的链接照常可用。
- 首页不再有流量趋势图、订阅卡片和推荐线路：套餐和用量在侧栏底部，线路在节点页。

## 组件

| 需求 | 使用的依赖 |
| --- | --- |
| 图标 | Tabler Icons，统一经过 [AppIcon](../desktop/src/components/AppIcon.vue) |
| 操作反馈 | Vue Sonner |
| 无障碍的基础交互件 | Reka UI |
| 表单、对话框、表格（尚未重做的页面） | Naive UI，颜色由 [App.vue](../desktop/src/App.vue) 里的 `themeOverrides` 对齐到上面的变量 |
| 地图 | MapLibre GL JS、world-atlas、topojson-client |

新做或重做的页面直接用 `design.css` 里的 `.panel`、`.button`、`.icon-button`、`.badge`、`.field` 等基础样式，不再新增 Naive UI 的用法。随应用分发的第三方字体和地图引擎的许可证在 [THIRD-PARTY-NOTICES.txt](../desktop/public/THIRD-PARTY-NOTICES.txt)。

## 验证

```bash
cd desktop
npm ci --replace-registry-host=always --registry=https://registry.npmjs.org --no-audit --no-fund
npm run test:unit && npm run build
npx playwright test --trace off
```

`http://127.0.0.1:1420/?preview=1#/` 是带示例数据的预览，不需要账号。和这次改版直接相关的测试：[首页与地图](../desktop/tests/home.spec.ts) · [侧栏与键盘操作](../desktop/tests/workspace-layout.spec.ts) · [主题和语言](../desktop/tests/language.spec.ts) · [网络检测](../desktop/tests/network-diagnostics.spec.ts)
