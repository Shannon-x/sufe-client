# 从公开参考到 Sufe 桌面界面

**先选一个操作。** 以「打开总览，确认当前线路，再切换节点」为例，用户依次需要看到连接状态、当前节点和切换入口。画草图时先放这三项，再决定地图的尺寸。Mullvad 桌面端可用来观察地图与连接操作的主次，Impeccable 可用来复查字号、对比度和多余装饰。这两项是设计参考。 [Mullvad 桌面源码](https://github.com/mullvad/mullvadvpn-app/tree/main/desktop) · [Impeccable](https://impeccable.style/)

## 把交互落到组件

| 页面需求 | 实际使用的依赖 | 在 Sufe 中看哪里 |
| --- | --- | --- |
| 总览显示节点的大致位置 | world-atlas 提供国界数据，topojson-client 转换地理轮廓 | 地图组件按节点名称推断地区，分别绘制可用节点和当前选择。[地图](../desktop/src/components/NetworkMap.vue) · [地区匹配](../desktop/src/utils/geo.ts) |
| 工具栏的搜索、刷新、日志图标保持一致 | Tabler Icons 的 Vue 包 | 通过统一的图标组件选择图形。只有图标的按钮由按钮本身提供可读名称。[图标组件](../desktop/src/components/AppIcon.vue) · [连接监控](../desktop/src/pages/Connections.vue) |
| 快速跳转支持键盘操作 | Reka UI 的 Dialog 与 Combobox | Ctrl+K 或 macOS 的 ⌘K 打开搜索，输入页面名，按 Enter 跳转。Esc 关闭弹窗。[快速跳转](../desktop/src/components/QuickJump.vue) |
| 操作完成后给出反馈 | Vue Sonner | 复制邀请代码后显示短提示。结账的待付款、开通中、已完成等状态则留在订单界面，方便继续操作。[账户](../desktop/src/pages/Account.vue) · [结账](../desktop/src/components/PurchaseModal.vue) |

库名及版本可以在仓库中核对。 [依赖清单](../desktop/package.json) · [Tabler Icons](https://tabler.io/icons) · [Reka UI](https://reka-ui.com/) · [Vue Sonner](https://vue-sonner.vercel.app/) · [world-atlas](https://github.com/topojson/world-atlas)

## 用状态决定样式，再验证

观察液态玻璃时，看地图经纬线穿过连接控件的地方。面板的弧形边缘会偏折底图，中央文字保持清晰。移动鼠标可以看到边缘反光跟随，切换出站模式可以看到透镜滑向新的选项。启用「减少动态效果」会停用跟随与弹性动画，启用「减少透明度」或高对比度会使用实色控件。[折射实现](../desktop/src/components/GlassRefraction.vue) · [材质样式](../desktop/src/styles/design.css) · [交互测试](../desktop/tests/glass-material.spec.ts)

1. **配色。** 页面背景用 `--bg`，内容区用 `--surface`，正文用 `--text`。例如套餐页在纸色底上直接展示名称、流量和价格，当前套餐用松绿色边线和文字标记。浅色与深色主题共用组件。[主题变量](../desktop/src/styles/design.css) · [套餐页](../desktop/src/pages/Plans.vue)
2. **状态。** 列出用户能观察到的变化。地图可显示已选节点，连接状态另由连接数据驱动。结账页收到付款确认后应先显示「正在开通」，收到最终状态才显示「订阅已就绪」。[总览](../desktop/src/pages/Dashboard.vue) · [支付回归测试](../desktop/tests/commerce.spec.ts)
3. **测试。** 实际按一次快捷键、切换一次主题，再缩小窗口。自动化检查快速跳转的焦点、深色套餐卡的文字对比度、手机宽度下进入工单详情的键盘操作。[键盘导航测试](../desktop/tests/workspace-layout.spec.ts) · [主题和语言测试](../desktop/tests/language.spec.ts)

在本云环境的仓库根目录执行以下命令可复查这些交互。支付流程使用模拟订单。

```bash
cd desktop
npm ci --replace-registry-host=always --registry=https://registry.npmjs.org --no-audit --no-fund
CHROMIUM_EXECUTABLE_PATH=/usr/bin/chromium npx playwright test tests/workspace-layout.spec.ts tests/language.spec.ts tests/commerce.spec.ts
```
