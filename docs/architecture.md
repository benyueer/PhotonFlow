# IMG-FULL 架构设计文档

> **产品定位：AI-first Lightroom**（非 Photoshop 替代品）
> 专注 RAW/照片后期处理 + AI 智能编辑，而非高级光栅编辑、文字排版、矢量绘图
> GUI 框架：egui + wgpu（纯 Rust 原生方案）

---

## 目录

1. [系统概览](#1-系统概览)
2. [技术栈](#2-技术栈)
3. [分层架构](#3-分层架构)
4. [渲染引擎](#4-渲染引擎)
5. [图像处理管线](#5-图像处理管线)
6. [色彩管理管线](#6-色彩管理管线)
7. [RAW 开发管线](#7-raw-开发管线)
8. [非破坏性编辑模型](#8-非破坏性编辑模型)
9. [AI/ML 集成](#9-aiml-集成)
10. [元操作与 Agent 系统](#10-元操作与-agent-系统)
11. [多线程与多进程架构](#11-多线程与多进程架构)
12. [数据流与内存模型](#12-数据流与内存模型)
13. [文档模型与文件格式](#13-文档模型与文件格式)
14. [历史记录与撤销系统](#14-历史记录与撤销系统)
15. [性能优化策略](#15-性能优化策略)
16. [项目结构](#16-项目结构)
17. [实施路线图](#17-实施路线图)
18. [难度评估](#18-难度评估)

---

## 1. 系统概览

### 1.1 产品定位

**AI-first Lightroom** — 一个桌面原生的 AI 驱动照片后期处理工具。

**核心能力：**
- **RAW/照片后期处理**（曝光、色彩、曲线、LUT、蒙版、预设）
- **AI 驱动的智能编辑**（语义分割、人像增强、天空替换、背景移除）
- **非破坏性编辑**（参数化调整栈、完整撤销/重做）

**不做 Photoshop 级功能：**
- ~~高级光栅编辑（克隆图章、修复画笔、频率分离）~~
- ~~文字排版、矢量绘图~~
- ~~液化变形（Liquify）~~ — 复杂度过高，Phase 1 不涉及
- ~~笔刷引擎（Brush Engine）~~ — 需要独立的压感/倾斜/湿边系统

**为什么选择 Lightroom 型而非 Photoshop 型：**
- Lightroom 型：adjustment stack + masks + presets + AI segmentation → 复杂度可控，差异化明确
- Photoshop 型：advanced raster editing + text + smart object + liquify + brush engine → 复杂度指数爆炸

### 1.2 架构理念

借鉴自成熟的生产系统：

| 借鉴对象 | 我们学到的 |
|---|---|
| **Figma** | 基于瓦片的渲染、时间切片、UI/渲染分离、GPU 优先合成 |
| **Photoshop Web** | Porter-Duff 图层模型、SIMD 加速、非破坏性编辑栈 |
| **Graphite 编辑器** | egui + wgpu 构建专业图形编辑器的可行性验证 |
| **Skylum/Aperty** | AI 优先的编辑工作流、预设驱动的用户体验、本地模型推理 |
| **darktable** | scene-linear 色彩管理、RAW 开发管线 |

### 1.3 高层架构

```
+------------------------------------------------------------------+
|                   单一 Rust 进程 (egui + wgpu)                    |
+------------------------------------------------------------------+
|                                                                    |
|  ┌──────────────────────────────────────────────────────────────┐ |
|  │ UI 层 (egui)                                                 │ |
|  │  工具栏 · 面板（egui_dock 停靠系统）· 属性检查器 · 预设浏览器 │ |
|  │  Agent 聊天 · 直方图 · 图层管理                               │ |
|  ├──────────────────────────────────────────────────────────────┤ |
|  │ 视口层 (wgpu)                                                │ |
|  │  图像渲染 · 瓦片管理 · 叠加层 · GPU 着色器                    │ |
|  ├──────────────────────────────────────────────────────────────┤ |
|  │ 引擎层 (Rust)                                                │ |
|  │  图像管线 · 图层合成器 · 色彩管理 · AI 引擎 · Agent 引擎      │ |
|  ├──────────────────────────────────────────────────────────────┤ |
|  │ 数据层                                                       │ |
|  │  文档模型 · 文件 I/O · 历史记录 · 缓存                        │ |
|  └──────────────────────────────────────────────────────────────┘ |
|                                                                    |
|  所有层共享同一进程内存，像素数据零拷贝                             |
+------------------------------------------------------------------+
```

**核心优势：**
- 无 WebView，无 IPC 桥接，无序列化开销
- UI 和引擎在同一进程同一内存空间
- 像素数据从引擎到 GPU 纹理零拷贝
- 完整的 Vulkan/Metal/DX12/OpenGL 访问（通过 wgpu）
- SIMD、rayon、ONNX Runtime 全部直接调用

---

## 2. 技术栈

### 2.1 核心技术

| 层级 | 技术 | 选型理由 |
|---|---|---|
| **GUI 框架** | egui + egui_dock | 纯 Rust 即时模式 GUI，Graphite 编辑器已验证，每帧 UI 仅 1-2ms |
| **GPU 渲染** | wgpu | 统一的 Vulkan/Metal/DX12/OpenGL 抽象层，同时用于 UI 和图像渲染 |
| **后端核心** | Rust | 零成本抽象，内存安全，SIMD 支持，原生线程 |
| **图像处理** | Rust（`image` crate + 自定义管线） | 接近原生速度，无 GC 停顿 |
| **AI 推理** | ONNX Runtime（Rust 绑定） | 跨平台，GPU 加速，广泛的模型支持 |
| **序列化** | MessagePack（文件格式）+ serde | 快速二进制序列化，紧凑存储 |
| **构建** | cargo | 标准 Rust 构建系统 |

### 2.2 关键 Rust Crate

```toml
[dependencies]
# GUI
egui = "0.31"              # 即时模式 GUI 框架
egui_dock = "0.15"         # 停靠/标签页系统
egui-wgpu = "0.31"         # egui 的 wgpu 渲染后端
eframe = "0.31"            # egui 应用框架（窗口管理）

# 序列化
serde = { version = "1", features = ["derive"] }
rmp-serde = "1"           # MessagePack 序列化

# 图像处理
image = "0.25"             # 图像 I/O（JPEG, PNG, TIFF, WebP）
imageproc = "0.25"         # 图像处理算法
rusttype = "0.9"           # 字体渲染

# GPU 计算
wgpu = "24.x"              # Vulkan/Metal/DX12/OpenGL 统一抽象

# AI/ML
ort = { version = "2", features = ["cuda", "tensorrt"] }  # ONNX Runtime
ndarray = "0.16"           # N 维数组

# 色彩科学
palette = "0.7"            # 色彩空间转换
lcms2 = "6"                # ICC 色彩管理

# 文件格式
psd = "0.3"                # PSD 读取
rawloader = "0.3"          # RAW 相机文件

# 异步运行时（用于 AI 推理和文件 I/O）
tokio = { version = "1", features = ["full"] }
rayon = "1.10"             # 数据并行
```

---

## 3. 分层架构

借鉴 Figma 对 UI、渲染和数据层的清晰分离。所有层在同一进程同一内存空间，无桥接层。

```
┌─────────────────────────────────────────────────────────────┐
│ 第 4 层：UI 层（egui）                                       │
│  工具栏 · 停靠面板（egui_dock）· 属性检查器 · 预设浏览器      │
├─────────────────────────────────────────────────────────────┤
│ 第 3 层：视口层（wgpu）                                      │
│  图像渲染 · 瓦片管理 · 叠加层系统 · GPU 着色器                │
├─────────────────────────────────────────────────────────────┤
│ 第 2 层：引擎层（Rust）                                      │
│  图像管线 · 合成器 · AI 引擎 · Agent 引擎                     │
├─────────────────────────────────────────────────────────────┤
│ 第 1 层：数据层                                              │
│  文档模型 · 文件 I/O · 历史记录 · 缓存                        │
└─────────────────────────────────────────────────────────────┘
```

### 3.1 第 4 层 — UI 层（egui）

职责：
- 即时模式 GUI（工具栏、面板、菜单、对话框）
- 停靠系统（egui_dock：可拖拽、标签页、拆分、浮动窗口）
- 用户输入处理（键盘快捷键、鼠标事件）
- 主题系统（暗色/亮色，通过 Visuals 自定义）

核心组件：
```
src/ui/
├── app.rs                     # 根布局，egui_dock 状态管理
├── panels/
│   ├── toolbar.rs             # 工具选择（裁剪、画笔等）
│   ├── property_inspector.rs  # 上下文敏感属性面板
│   ├── preset_browser.rs      # 预设库（网格布局）
│   ├── histogram.rs           # 实时直方图（egui 绘图 API）
│   ├── layers_panel.rs        # 图层管理（树视图）
│   ├── history_panel.rs       # 撤销/重做历史
│   └── agent_chat.rs          # 自然语言输入（文本框 + 消息列表）
├── widgets/
│   ├── color_picker.rs        # 自定义颜色选择器
│   ├── curve_editor.rs        # 曲线编辑器（自定义绘制）
│   ├── slider_group.rs        # 带标签的滑块组
│   └── image_grid.rs          # 预设/缩略图网格
├── theme.rs                   # 主题定义（暗色/亮色/自定义）
└── state.rs                   # UI 状态管理
```

**为什么用 egui 而非 React：**
- 即时模式天然适合工具密集型 UI（无状态同步开销）
- UI 和引擎在同一进程，像素数据零拷贝
- 每帧 UI 仅 1-2ms，剩余全部给图像处理
- egui_dock 提供专业级停靠/标签页系统
- Graphite 编辑器已验证 egui 构建专业图形编辑器的可行性

### 3.2 第 3 层 — 视口层（wgpu）

职责：
- GPU 加速图像渲染（Vulkan/Metal/DX12/OpenGL，通过 wgpu 统一抽象）
- 叠加层绘制（选区、裁剪引导、蒙版）
- 平移/缩放平滑插值
- 实时滤镜预览

架构（借鉴 Figma 的基于瓦片的方法）：
```
┌──────────────────────────────────────┐
│ wgpu 渲染管线                         │
│ ┌──────────────────────────────────┐ │
│ │ 瓦片管理器                       │ │
│ │  - 将视口分割为瓦片              │ │
│ │  - 跟踪脏区域                   │ │
│ │  - 管理瓦片缓存（GPU 纹理）      │ │
│ ├──────────────────────────────────┤ │
│ │ 合成着色器（WGSL）               │ │
│ │  - 图层混合（Porter-Duff）       │ │
│ │  - 调整 LUT 应用                │ │
│ │  - 蒙版裁剪                     │ │
│ ├──────────────────────────────────┤ │
│ │ 叠加着色器                       │ │
│ │  - 选区轮廓                     │ │
│ │  - 裁剪手柄                     │ │
│ │  - 画笔光标                     │ │
│ │  - AI 蒙版可视化                │ │
│ └──────────────────────────────────┘ │
└──────────────────────────────────────┘
```

**视口嵌入方式：**
- egui 通过 `Shape::Callback` 或 render-to-texture 嵌入 wgpu 渲染
- 图像引擎直接写入 wgpu 纹理，UI 层零拷贝显示
- 叠加层（选区、光标）由 egui 的绘图 API 在 UI 层绘制

### 3.3 第 2 层 — 引擎层（Rust）

计算核心。完全在 Rust 中运行，通过函数调用直接交互。

```
src/engine/
├── engine/
│   ├── pipeline/
│   │   ├── mod.rs              # 管线编排
│   │   ├── exposure.rs         # 曝光、亮度、对比度
│   │   ├── color.rs            # 白平衡、色温、色调
│   │   ├── curves.rs           # 色调曲线（参数化 + 控制点）
│   │   ├── hsl.rs              # 色相/饱和度/明度
│   │   ├── lut.rs              # 3D LUT 应用
│   │   ├── sharpen.rs          # USM 锐化、细节
│   │   ├── denoise.rs          # 降噪
│   │   ├── vignette.rs         # 暗角效果
│   │   └── grain.rs            # 胶片颗粒
│   ├── compositor/
│   │   ├── mod.rs              # 图层合成引擎
│   │   ├── blend.rs            # 混合模式（26 种）
│   │   ├── porter_duff.rs      # Porter-Duff 算子
│   │   └── mask.rs             # 蒙版应用
│   ├── color/
│   │   ├── mod.rs              # 色彩管理
│   │   ├── profile.rs          # ICC 配置文件处理
│   │   ├── spaces.rs           # sRGB、Display P3、ProPhoto RGB
│   │   └── convert.rs          # 色彩空间转换
│   └── format/
│       ├── mod.rs              # 格式注册
│       ├── psd.rs              # PSD 读写
│       ├── raw.rs              # RAW 相机文件
│       └── project.rs          # 原生 .imgfull 格式
├── ai/
│   ├── mod.rs                  # AI 引擎编排器
│   ├── segmentation.rs         # 语义分割
│   ├── face.rs                 # 人脸检测与关键点
│   ├── portrait.rs             # 人像增强
│   └── models/
│       ├── loader.rs           # ONNX 模型加载
│       └── registry.rs         # 模型注册表
├── agent/
│   ├── mod.rs                  # Agent 引擎
│   ├── intent.rs               # 意图解析（LLM）
│   ├── planner.rs              # 操作规划
│   ├── executor.rs             # 元操作执行
│   └── meta_ops/
│       ├── mod.rs              # 元操作注册表
│       ├── adjust.rs           # 调整类元操作
│       ├── transform.rs        # 变换类元操作
│       ├── retouch.rs          # 修饰类元操作
│       └── mask_ops.rs         # 基于蒙版的元操作
└── api/
    ├── mod.rs                  # 引擎 API（供 UI 层调用）
    ├── image.rs                # 图像操作接口
    ├── ai.rs                   # AI 操作接口
    ├── agent.rs                # Agent 接口
    └── project.rs              # 项目文件接口
```

### 3.4 第 1 层 — 数据层

```
src/data/
├── document.rs                 # 文档模型（树结构）
├── layer.rs                    # 图层类型和属性
├── history.rs                  # 命令历史（撤销/重做）
├── cache.rs                    # 瓦片缓存、缩略图缓存
├── preset.rs                   # 预设存储和管理
└── project.rs                  # 项目文件 I/O
```

---

## 4. 渲染引擎

### 4.1 设计理念

借鉴 Figma 的架构：
- **基于瓦片的渲染**：Canvas 分割为 256×256 瓦片，仅渲染可见瓦片
- **局部失效**：仅重新计算脏瓦片
- **GPU 优先合成**：图层混合在 wgpu/WGSL 着色器中完成
- **时间切片**：优先处理本地编辑，后台渲染延后

### 4.2 wgpu 渲染管线

```
┌──────────────────────────────────────────────────────────────┐
│ 渲染管线（每帧）                                              │
│                                                               │
│  1. 视口更新                                                  │
│     ├─ 计算可见瓦片（视锥剔除）                                │
│     ├─ 根据缩放确定 LOD 级别                                  │
│     └─ 从引擎请求缺失瓦片                                     │
│                                                               │
│  2. 瓦片合成                                                  │
│     ├─ 对每个可见瓦片：                                        │
│     │   ├─ 绑定图层纹理（来自缓存或引擎）                       │
│     │   ├─ 应用调整着色器（曝光、色彩等）                       │
│     │   ├─ 合成图层（Porter-Duff 混合模式）                    │
│     │   ├─ 应用蒙版（裁剪）                                    │
│     │   └─ 写入瓦片帧缓冲区                                   │
│     └─ 对使用相同着色器的瓦片进行批量绘制调用                    │
│                                                               │
│  3. 叠加层渲染                                                │
│     ├─ 选区轮廓（蚂蚁线）                                     │
│     ├─ 裁剪矩形与手柄                                         │
│     ├─ 画笔光标与笔触预览                                     │
│     ├─ AI 蒙版可视化（彩色叠加）                               │
│     └─ 参考线与标尺                                           │
│                                                               │
│  4. 最终合成                                                  │
│     ├─ 将瓦片纹理合并到视口                                    │
│     ├─ 应用视口变换（平移/缩放/旋转）                           │
│     └─ 通过 requestAnimationFrame 呈现到屏幕                  │
└──────────────────────────────────────────────────────────────┘
```

### 4.3 GPU 着色器架构

```glsl
// 核心合成片段着色器（简化版）
#version 300 es
precision highp float;

uniform sampler2D u_layerTexture;    // 当前图层像素
uniform sampler2D u_destTexture;     // 目标（下方）像素
uniform sampler2D u_maskTexture;     // 图层蒙版
uniform int u_blendMode;            // 混合模式枚举
uniform float u_opacity;            // 图层不透明度 0-1

in vec2 v_texCoord;
out vec4 fragColor;

// Porter-Duff "源覆盖"（Source Over）
vec4 sourceOver(vec4 src, vec4 dst) {
    float outA = src.a + dst.a * (1.0 - src.a);
    vec3 outRGB = src.rgb * src.a + dst.rgb * dst.a * (1.0 - src.a);
    return vec4(outRGB / max(outA, 0.001), outA);
}

// 混合模式函数（26 种模式）
vec3 blendMultiply(vec3 s, vec3 d) { return s * d; }
vec3 blendScreen(vec3 s, vec3 d) { return s + d - s * d; }
vec3 blendOverlay(vec3 s, vec3 d) {
    return mix(2.0*s*d, 1.0 - 2.0*(1.0-s)*(1.0-d), step(0.5, d));
}
// ... （全部 26 种混合模式）

void main() {
    vec4 src = texture(u_layerTexture, v_texCoord);
    vec4 dst = texture(u_destTexture, v_texCoord);
    float mask = texture(u_maskTexture, v_texCoord).r;

    // 应用混合模式
    vec3 blended = applyBlendMode(src.rgb, dst.rgb, u_blendMode);
    vec4 result = vec4(blended, src.a);

    // 应用蒙版和不透明度
    result.a *= mask * u_opacity;

    // Porter-Duff 合成
    fragColor = sourceOver(result, dst);
}
```

### 4.4 调整着色器管线

每个调整都是一个 GPU 着色器通道，以非破坏性方式应用：

```glsl
// 曝光调整着色器
uniform float u_exposure;      // EV 档位（-5 到 +5）
uniform float u_contrast;      // -100 到 100
uniform float u_highlights;    // -100 到 100
uniform float u_shadows;       // -100 到 100
uniform float u_whites;        // -100 到 100
uniform float u_blacks;        // -100 到 100

vec3 applyExposure(vec3 color) {
    // 曝光：乘以 2^EV
    color *= pow(2.0, u_exposure);

    // 对比度：围绕中点的 S 形曲线
    float mid = 0.5;
    color = mix(vec3(mid), color, 1.0 + u_contrast);

    // 高光/阴影：基于亮度的调整
    float lum = dot(color, vec3(0.2126, 0.7152, 0.0722));
    float highlightMask = smoothstep(0.5, 1.0, lum);
    float shadowMask = 1.0 - smoothstep(0.0, 0.5, lum);
    color += highlightMask * u_highlights * 0.5;
    color += shadowMask * u_shadows * 0.5;

    return clamp(color, 0.0, 1.0);
}
```

### 4.5 LUT 应用（GPU）

3D LUT 作为纹理查找在着色器中应用：

```glsl
uniform sampler3D u_lutTexture;  // 3D LUT 作为 3D 纹理
uniform float u_lutIntensity;    // 0-1 与原始图像混合

vec3 applyLUT(vec3 color) {
    vec3 lutColor = texture(u_lutTexture, color).rgb;
    return mix(color, lutColor, u_lutIntensity);
}
```

### 4.6 瓦片缓存策略

```
┌─────────────────────────────────────────────┐
│ 瓦片缓存架构                                  │
│                                              │
│  GPU 纹理图集（VRAM）                         │
│  ┌────┬────┬────┬────┐                       │
│  │ T0 │ T1 │ T2 │ T3 │  ← 256×256 瓦片      │
│  ├────┼────┼────┼────┤    RGBA 8-bit         │
│  │ T4 │ T5 │ T6 │ T7 │    或 RGBA 16-bit    │
│  ├────┼────┼────┼────┤                       │
│  │ T8 │ T9 │... │ TN │    N = 图集中最大瓦片数│
│  └────┴────┴────┴────┘                       │
│                                              │
│  缓存策略：LRU 淘汰                          │
│  脏标记：每瓦片世代计数器                      │
│  LOD：4 级（100%、50%、25%、12.5%）          │
└─────────────────────────────────────────────┘
```

---

## 5. 图像处理管线

### 5.1 非破坏性管线架构

借鉴 Lightroom/Photoshop 的非破坏性模型：

```
┌──────────────────────────────────────────────────────────────┐
│ 非破坏性管线                                                  │
│                                                               │
│  原始图像（不可变，存储在磁盘上）                                │
│       │                                                       │
│       ▼                                                       │
│  ┌─────────────────────────────────────┐                     │
│  │ 调整栈（有序列表）                    │                     │
│  │  1. 白平衡                           │                     │
│  │  2. 曝光                             │                     │
│  │  3. 对比度                           │                     │
│  │  4. 高光 / 阴影                      │                     │
│  │  5. 色调曲线                         │                     │
│  │  6. HSL 调整                         │                     │
│  │  7. 色彩分级                         │                     │
│  │  8. 3D LUT                           │                     │
│  │  9. 锐化                             │                     │
│  │  10. 降噪                            │                     │
│  │  11. 暗角                            │                     │
│  │  12. 颗粒                            │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 蒙版系统（每个调整独立蒙版）          │                     │
│  │  - AI 生成的蒙版                     │                     │
│  │  - 画笔绘制的蒙版                    │                     │
│  │  - 渐变蒙版                          │                     │
│  │  - 亮度/色彩范围蒙版                 │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  渲染输出（按需计算，已缓存）                                    │
└──────────────────────────────────────────────────────────────┘
```

### 5.2 调整参数结构

```rust
#[derive(Serialize, Deserialize, Clone)]
pub struct AdjustmentStack {
    pub white_balance: WhiteBalance,
    pub exposure: Exposure,
    pub tone_curve: ToneCurve,
    pub hsl: HslAdjustment,
    pub color_grading: ColorGrading,
    pub lut: Option<LutAdjustment>,
    pub sharpen: Sharpen,
    pub denoise: Denoise,
    pub vignette: Vignette,
    pub grain: Grain,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Exposure {
    pub exposure: f32,      // -5.0 到 +5.0 EV
    pub contrast: f32,      // -100 到 +100
    pub highlights: f32,    // -100 到 +100
    pub shadows: f32,       // -100 到 +100
    pub whites: f32,        // -100 到 +100
    pub blacks: f32,        // -100 到 +100
}

#[derive(Serialize, Deserialize, Clone)]
pub struct WhiteBalance {
    pub temperature: f32,   // -100 到 +100（蓝 ↔ 黄）
    pub tint: f32,          // -100 到 +100（绿 ↔ 品红）
    pub preset: Option<String>, // 日光、阴天、钨丝灯等
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ToneCurve {
    pub rgb: Curve,         // 主曲线
    pub red: Curve,         // 红色通道曲线
    pub green: Curve,       // 绿色通道曲线
    pub blue: Curve,        // 蓝色通道曲线
}

#[derive(Serialize, Deserialize, Clone)]
pub struct HslAdjustment {
    pub hue: [f32; 8],         // 每色相色相偏移
    pub saturation: [f32; 8],  // 每色相饱和度
    pub luminance: [f32; 8],   // 每色相亮度
    // 色相：红、橙、黄、绿、青、蓝、紫、品红
}
```

### 5.3 管线执行模式

| 模式 | 分辨率 | 使用场景 | 延迟目标 |
|---|---|---|---|
| **预览** | 1/4 分辨率 | 滑块拖动 | <16ms（60fps） |
| **标准** | 全分辨率 | 静态视图，单次调整 | <100ms |
| **导出** | 全分辨率，所有图层 | 最终输出 | 不限 |
| **缩略图** | 256×256 | 浏览器、胶片条 | <50ms |

---

## 6. 色彩管理管线

> **难度：高** — 专业摄影软件的核心差异点

### 6.1 色彩管理架构

```
┌──────────────────────────────────────────────────────────────┐
│ 色彩管理管线                                                   │
│                                                               │
│  RAW 文件                                                     │
│  └─ 相机色彩空间（Camera RGB，非标准）                         │
│       │                                                       │
│       ▼                                                       │
│  ┌─────────────────────────────────────┐                     │
│  │ 1. 相机标定（Camera Calibration）     │                     │
│  │    - DNG 色彩矩阵                    │                     │
│  │    - 相机 → XYZ 转换                 │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 2. 工作色彩空间（Scene Linear）       │                     │
│  │    - 线性光、场景参考                 │                     │
│  │    - 选择：ProPhoto RGB / ACEScg     │                     │
│  │    - 所有调整在此空间进行             │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 3. 调整栈（在此空间执行）             │                     │
│  │    - 曝光、曲线、HSL、色彩分级       │                     │
│  │    - 所有操作在线性光下正确           │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 4. 显示转换（Display Transform）      │                     │
│  │    - 工作空间 → 显示空间              │                     │
│  │    - 应用色调映射（Tone Mapping）     │                     │
│  │    - 应用 ICC 配置文件                │                     │
│  │    - sRGB / Display P3 / HDR         │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 5. 软打样（Soft Proofing）           │                     │
│  │    - 模拟打印输出效果                 │                     │
│  │    - 加载打印机 ICC 配置文件          │                     │
│  │    - 色域映射（Gamut Mapping）        │                     │
│  └─────────────────────────────────────┘                     │
└──────────────────────────────────────────────────────────────┘
```

### 6.2 关键色彩空间

| 色彩空间 | 用途 | 色域 |
|---|---|---|
| **Camera RGB** | 相机原始数据 | 相机特定 |
| **XYZ** | 设备无关的中间空间 | CIE 标准 |
| **ProPhoto RGB** | 工作空间（推荐） | 最大色域 |
| **ACEScg** | 工作空间（ACES 流程） | ACES 标准 |
| **sRGB** | 显示/输出（标准） | 最小 |
| **Display P3** | 显示（现代显示器） | 中等 |
| **Rec. 2020** | HDR 显示 | 大 |

### 6.3 色调映射（Tone Mapping）

从 scene-linear 到 display-referred 的关键步骤：

```wgsl
// ACES 色调映射（标准电影级）
fn aces_tonemap(color: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return saturate((color * (a * color + b)) / (color * (c * color + d) + e));
}

// Reinhard 色调映射（简单）
fn reinhard_tonemap(color: vec3<f32>) -> vec3<f32> {
    return color / (1.0 + color);
}
```

---

## 7. RAW 开发管线

> **难度：高** — 专业摄影软件的基础能力

### 7.1 RAW 处理流程

```
┌──────────────────────────────────────────────────────────────┐
│ RAW 开发管线                                                   │
│                                                               │
│  RAW 文件（CR2/NEF/ARW/DNG）                                 │
│       │                                                       │
│       ▼                                                       │
│  ┌─────────────────────────────────────┐                     │
│  │ 1. 解码（Decode）                     │                     │
│  │    - 读取 Bayer/X-Trans 阵列         │                     │
│  │    - 读取元数据（ISO、快门、光圈）     │                     │
│  │    - 读取白平衡预设                    │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 2. 去马赛克（Demosaic）              │                     │
│  │    - Bayer → 全分辨率 RGB             │                     │
│  │    - 算法：AHD / DHT / VNG           │                     │
│  │    - 边缘感知插值减少伪色             │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 3. 镜头校正（Lens Correction）        │                     │
│  │    - 畸变校正（Distortion）           │                     │
│  │    - 暗角校正（Vignetting）           │                     │
│  │    - 色差校正（Chromatic Aberration） │                     │
│  │    - 数据来源：Lensfun 数据库         │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 4. 高光恢复（Highlight Recovery）     │                     │
│  │    - 恢复过曝通道                     │                     │
│  │    - 利用相邻通道插值                 │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 5. 降噪（Denoise）                   │                     │
│  │    - 传感器噪声模型                   │                     │
│  │    - 亮度/色度分离降噪               │                     │
│  │    - 保留细节的非局部均值             │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────┐                     │
│  │ 6. 色彩空间转换                      │                     │
│  │    - Camera RGB → 工作空间           │                     │
│  │    - 应用相机标定矩阵                │                     │
│  └──────────────┬──────────────────────┘                     │
│                 │                                              │
│                 ▼                                              │
│         Scene Linear 图像（进入调整栈）                        │
└──────────────────────────────────────────────────────────────┘
```

### 7.2 RAW 解码库选型

| 库 | 语言 | 优点 | 缺点 |
|---|---|---|---|
| **rawloader** | Rust | 原生 Rust，轻量 | 格式支持有限 |
| **libraw** | C++ | 格式支持最全 | 需要 FFI 绑定 |
| **rawpy** | Python | 易用 | 不适合生产 |
| **darktable 原生** | C | 最专业 | 难以提取 |

**推荐**：Phase 1 使用 rawloader，后续可集成 libraw 获得更广泛的格式支持。

---

## 8. 非破坏性编辑模型

### 7.1 设计原则

1. **原始图像不可变** — 磁盘上的原始文件永不修改
2. **所有编辑都是参数化的** — 以参数存储，渲染时应用
3. **调整栈是有序的** — 变化从上到下传播
4. **蒙版是独立的** — 每个调整可以有自己的蒙版
5. **历史记录是真实来源** — 撤销/重做操作调整栈

### 7.2 智能滤镜管线

```
带智能滤镜的图层：
  ┌──────────────────────────────┐
  │ 原始像素（已缓存）             │
  └──────────┬───────────────────┘
             │
  ┌──────────▼───────────────────┐
  │ 智能滤镜栈：                   │
  │  1. 高斯模糊（半径=5）         │
  │  2. USM 锐化（数量=80）        │
  │  3. 降噪                      │
  │  每个都有独立蒙版              │
  └──────────┬───────────────────┘
             │
  ┌──────────▼───────────────────┐
  │ 滤镜结果（已缓存）             │
  └──────────────────────────────┘
```

---

## 9. AI/ML 集成

### 8.1 模型架构

```
┌──────────────────────────────────────────────────────────────┐
│ AI 引擎架构                                                   │
│                                                               │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 模型管理器                                           │     │
│  │  - 模型加载/卸载（懒加载）                            │     │
│  │  - 模型缓存（热模型保留在 VRAM 中）                    │     │
│  │  - 版本管理                                          │     │
│  └──────────────────┬──────────────────────────────────┘     │
│                     │                                          │
│  ┌──────────────────▼──────────────────────────────────┐     │
│  │ 推理运行时（ONNX Runtime）                            │     │
│  │  - CPU 执行提供程序（默认）                            │     │
│  │  - CUDA 执行提供程序（NVIDIA GPU）                     │     │
│  │  - DirectML 执行提供程序（Windows GPU）                │     │
│  │  - CoreML 执行提供程序（macOS）                        │     │
│  └──────────────────┬──────────────────────────────────┘     │
│                     │                                          │
│  ┌──────────────────▼──────────────────────────────────┐     │
│  │ 模型库                                               │     │
│  │                                                      │     │
│  │  语义分割：                                           │     │
│  │  ├─ DeepLabV3+（ResNet-101）→ 21 类                  │     │
│  │  ├─ SegFormer-B2 → 更高精度                          │     │
│  │  └─ 输出：逐像素类别掩码                              │     │
│  │                                                      │     │
│  │  人像/人物：                                          │     │
│  │  ├─ SAM（Segment Anything）→ 通用分割                 │     │
│  │  ├─ MODNet → 人像抠图（发丝级）                       │     │
│  │  └─ MediaPipe Face → 468 关键点 + 网格               │     │
│  │                                                      │     │
│  │  场景理解：                                           │     │
│  │  ├─ 天空检测 → 天空替换                               │     │
│  │  ├─ 植被检测 → 选择性色彩                             │     │
│  │  └─ 水体检测 → 反射控制                               │     │
│  │                                                      │     │
│  │  自动增强：                                           │     │
│  │  ├─ NIMA（神经图像评估）→ 质量评分                    │     │
│  │  └─ 自定义回归模型 → 参数预测                         │     │
│  └──────────────────────────────────────────────────────┘     │
└──────────────────────────────────────────────────────────────┘
```

### 8.2 语义分割管线

```
输入图像（4K）
    │
    ▼
┌───────────────────────┐
│ 预处理                  │
│  - 缩放至 512×512       │  ← 模型输入尺寸
│  - 归一化（ImageNet）    │
│  - HWC → CHW            │
└───────────┬───────────┘
            │
┌───────────▼───────────┐
│ ONNX 推理              │
│  - DeepLabV3+ / SAM    │  ← ~50ms GPU，~300ms CPU
│  - 输出：[1, C, H, W]  │
└───────────┬───────────┘
            │
┌───────────▼───────────┐
│ 后处理                  │
│  - 逐像素 Argmax        │
│  - 缩放回原始尺寸        │
│  - 应用 CRF 精细化       │  ← 可选：更清晰的边界
│  - 生成逐类别二值蒙版    │
└───────────┬───────────┘
            │
            ▼
    语义蒙版：
    ┌──────────────────────────────┐
    │ person_mask  (binary uint8)  │ ← 用于人像编辑
    │ sky_mask     (binary uint8)  │ ← 用于天空替换
    │ grass_mask   (binary uint8)  │ ← 用于选择性色彩
    │ water_mask   (binary uint8)  │ ← 用于反射控制
    │ building_mask(binary uint8)  │
    │ ...（21 类）                 │
    └──────────────────────────────┘
```

### 8.3 人脸检测与关键点

```rust
pub struct FaceDetection {
    pub bbox: BBox,              // 人脸边界框
    pub landmarks: FaceLandmarks, // 468 个 3D 关键点（MediaPipe）
    pub confidence: f32,
    pub pose: HeadPose,          // 偏航、俯仰、翻滚
}

pub struct FaceLandmarks {
    pub jawline: [Point3D; 33],      // 下颌轮廓
    pub left_eyebrow: [Point3D; 10], // 左眉
    pub right_eyebrow: [Point3D; 10],// 右眉
    pub nose_bridge: [Point3D; 4],   // 鼻梁
    pub nose_tip: [Point3D; 5],      // 鼻尖
    pub left_eye: [Point3D; 16],     // 左眼
    pub right_eye: [Point3D; 16],    // 右眼
    pub lips_outer: [Point3D; 20],   // 外唇
    pub lips_inner: [Point3D; 20],   // 内唇
    pub face_oval: [Point3D; 36],    // 面部椭圆（用于瘦脸）
    pub forehead: [Point3D; 10],     // 前额
    // ... 共 468 个点
}
```

### 8.4 AI 模型性能目标

| 模型 | 任务 | GPU（RTX 3060） | CPU（i7-12700） | 模型大小 |
|---|---|---|---|---|
| DeepLabV3+ | 语义分割 | ~30ms | ~200ms | ~230MB |
| SAM ViT-B | 通用分割 | ~50ms | ~500ms | ~375MB |
| MediaPipe Face | 人脸检测 + 关键点 | ~10ms | ~50ms | ~5MB |
| MODNet | 人像抠图 | ~20ms | ~150ms | ~70MB |
| NIMA | 图像质量评估 | ~5ms | ~30ms | ~15MB |

### 8.5 模型加载策略

```
┌─────────────────────────────────────────────┐
│ 模型生命周期                                  │
│                                              │
│  应用启动：                                   │
│  └─ 加载人脸检测（体积小，常驻）               │
│                                              │
│  用户打开 AI 工具：                            │
│  └─ 加载分割模型（按需）                      │
│                                              │
│  用户触发"智能增强"：                          │
│  └─ 加载 NIMA + 回归模型                      │
│                                              │
│  模型空闲 > 5 分钟：                          │
│  └─ 从 GPU 卸载，保留在系统内存中              │
│                                              │
│  模型空闲 > 30 分钟：                         │
│  └─ 从系统内存卸载                            │
└─────────────────────────────────────────────┘
```

---

## 10. 元操作与 Agent 系统

> **Phase 3** — 在核心渲染管线和 AI 分割完成后实施

### 9.1 架构概览

```
┌──────────────────────────────────────────────────────────────┐
│ Agent 系统架构                                                │
│                                                               │
│  用户输入："把天空调暗一些，让人物更突出"                        │
│       │                                                       │
│       ▼                                                       │
│  ┌─────────────────────────────────────────────┐             │
│  │ 意图解析器（LLM）                             │             │
│  │  输入：自然语言字符串                          │             │
│  │  输出：结构化意图                              │             │
│  │                                              │             │
│  │  {                                           │             │
│  │    "operations": [                           │             │
│  │      {                                       │             │
│  │        "target": "sky",                      │             │
│  │        "action": "adjust_exposure",          │             │
│  │        "params": { "exposure": -1.5 }        │             │
│  │      },                                      │             │
│  │      {                                       │             │
│  │        "target": "person",                   │             │
│  │        "action": "adjust_exposure",          │             │
│  │        "params": { "exposure": +0.5 }        │             │
│  │      }                                       │             │
│  │    ]                                         │             │
│  │  }                                           │             │
│  └──────────────┬──────────────────────────────┘             │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────┐             │
│  │ 规划器                                        │             │
│  │  - 解析 "sky" → 运行分割模型                  │             │
│  │  - 解析 "person" → 使用人物蒙版               │             │
│  │  - 排序操作（分割优先）                        │             │
│  │  - 验证参数                                   │             │
│  └──────────────┬──────────────────────────────┘             │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────┐             │
│  │ 执行器                                        │             │
│  │  步骤 1：调用 AI 分割                         │             │
│  │  步骤 2：创建蒙版调整（天空）                  │             │
│  │  步骤 3：创建蒙版调整（人物）                  │             │
│  │  步骤 4：提交到历史记录                        │             │
│  └─────────────────────────────────────────────┘             │
└──────────────────────────────────────────────────────────────┘
```

### 9.2 元操作注册表

Agent 可组合的原子构建块：

```rust
pub trait MetaOperation {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters(&self) -> Vec<ParamSpec>;
    fn execute(&self, ctx: &mut EditContext, params: &Params) -> Result<EditResult>;
    fn preview(&self, ctx: &EditContext, params: &Params) -> Result<PreviewData>;
}

// ── 调整操作 ────────────────────────────────────────────────

pub struct AdjustExposure;       // 曝光、对比度、高光、阴影
pub struct AdjustWhiteBalance;   // 色温、色调
pub struct AdjustToneCurve;      // RGB/R/G/B 控制点曲线
pub struct AdjustHSL;            // 逐色相色相、饱和度、亮度
pub struct AdjustColorGrading;   // 阴影/中间调/高光着色
pub struct ApplyLUT;             // 3D LUT 文件
pub struct AdjustSharpen;        // 数量、半径、细节
pub struct AdjustDenoise;        // 亮度、色彩、细节
pub struct AdjustVignette;       // 数量、中点、圆度
pub struct ApplyGrain;           // 数量、大小、粗糙度

// ── 变换操作 ────────────────────────────────────────────────

pub struct Crop;                 // 矩形、角度、宽高比
pub struct Rotate;               // 角度（任意或 90/180/270）
pub struct Flip;                 // 水平 / 垂直
pub struct Resize;               // 宽度、高度、重采样方法
pub struct Warp;                 // 基于网格的变形
pub struct Liquify;              // 基于画笔的网格变形
pub struct PerspectiveCorrect;   // 水平/垂直校正

// ── 修饰操作 ────────────────────────────────────────────────

pub struct CloneStamp;           // 源点、画笔大小
pub struct HealingBrush;         // 内容感知填充
pub struct SpotRemoval;          // 自动斑点检测 + 去除
pub struct FrequencySeparation;  // 高低频分离

// ── 蒙版操作 ────────────────────────────────────────────────

pub struct CreateAIMask;         // 语义类别 → 蒙版
pub struct CreateBrushMask;      // 绘制蒙版
pub struct CreateGradientMask;   // 线性/径向渐变
pub struct CreateLuminanceMask;  // 亮度范围选择
pub struct CreateColorMask;      // 色彩范围选择
pub struct RefineMask;           // 边缘精化、羽化

// ── 复合操作 ────────────────────────────────────────────────

pub struct SkyReplacement;       // 检测天空 + 替换 + 重新打光
pub struct BackgroundRemoval;    // 人物分割 + alpha
pub struct FaceRetouch;          // 皮肤平滑、瑕疵去除
pub struct FaceReshape;          // 关键点引导的液化
pub struct TeethWhitening;       // 牙齿蒙版 + 去饱和 + 提亮
pub struct EyeEnhance;           // 眼睛蒙版 + 提亮 + 锐化
```

### 9.3 液化 / 瘦脸实现

最复杂的元操作。使用人脸关键点驱动网格变形：

```
┌──────────────────────────────────────────────────────────────┐
│ 瘦脸管线                                                      │
│                                                               │
│  1. 检测                                                     │
│     └─ MediaPipe Face → 468 关键点                            │
│                                                               │
│  2. 区域映射                                                  │
│     ├─ 下颌关键点 → "面部椭圆"区域                            │
│     ├─ 脸颊关键点 → "脸颊"区域                               │
│     ├─ 鼻子关键点 → "鼻子"区域                               │
│     └─ 眼睛关键点 → "眼睛"区域                               │
│                                                               │
│  3. 控制点                                                    │
│     └─ 将关键点映射到网格控制点                                │
│       （薄板样条或自由形变）                                   │
│                                                               │
│  4. 变形                                                     │
│     ├─ "瘦脸"：将下颌控制点向内移动                           │
│     ├─ "大眼"：将眼睛区域控制点向外缩放                       │
│     ├─ "瘦鼻"：水平压缩鼻子区域                              │
│     └─ "提高颧骨"：将脸颊控制点向上移动                       │
│                                                               │
│  5. 网格插值                                                  │
│     └─ 使用 B 样条或薄板样条插值从控制点计算平滑变形场         │
│                                                               │
│  6. 像素扭曲                                                  │
│     └─ 对每个输出像素，在扭曲坐标处采样源像素                  │
│       双线性插值实现亚像素精度                                 │
└──────────────────────────────────────────────────────────────┘
```

```rust
pub struct LiquifyParams {
    pub center: Point2D,           // 画笔中心
    pub radius: f32,               // 画笔半径
    pub strength: f32,             // 变形强度 0-1
    pub mode: LiquifyMode,         // 推、拉、旋转、收缩
    pub direction: Option<Vec2D>,  // 推/拉方向
}

pub struct FaceReshapeParams {
    pub jaw_slim: f32,             // -1 到 +1（负值 = 更宽）
    pub cheek_slim: f32,           // -1 到 +1
    pub forehead_height: f32,      // -1 到 +1
    pub chin_length: f32,          // -1 到 +1
    pub eye_size: f32,             // -1 到 +1
    pub nose_width: f32,           // -1 到 +1
    pub nose_length: f32,          // -1 到 +1
    pub lip_fullness: f32,         // -1 到 +1
    pub smile: f32,                // -1 到 +1
}
```

### 9.4 LLM 集成

```rust
pub struct AgentConfig {
    pub provider: LLMProvider,     // OpenAI、Anthropic、本地
    pub model: String,             // gpt-4o、claude-sonnet 等
    pub api_key: Option<String>,   // 云服务提供商密钥
    pub local_model_path: Option<PathBuf>, // 本地 LLM 路径
    pub temperature: f32,
    pub max_tokens: usize,
}

pub struct IntentParser {
    llm: LLMClient,
    system_prompt: String,
    operation_schema: serde_json::Value, // 所有元操作的 JSON Schema
}

impl IntentParser {
    pub async fn parse(&self, user_input: &str, context: &ImageContext) -> Result<Intent> {
        let prompt = format!(
            "用户想要编辑一张图片。他们的请求：\"{user_input}\"
            
            当前图片信息：{context}
            
            可用操作：{schema}
            
            返回一个 JSON 格式的操作计划。"
        );
        
        let response = self.llm.complete(&prompt).await?;
        serde_json::from_str(&response)
    }
}
```

### 9.5 Agent 交互示例

| 用户输入 | 意图 | 操作序列 |
|---|---|---|
| "瘦脸" | 面部重塑 | `FaceDetect` → `FaceReshape(jaw_slim=-0.3)` |
| "把天空换成日落" | 天空替换 | `CreateAIMask(sky)` → `SkyReplacement(sunset_preset)` |
| "让人物更亮，背景压暗" | 选择性曝光 | `CreateAIMask(person)` → `AdjustExposure(+0.5, mask=person)` → `AdjustExposure(-1.0, mask=!person)` |
| "去除背景" | 背景移除 | `CreateAIMask(person)` → `BackgroundRemoval(person_mask)` |
| "胶片风格" | 胶片效果 | `ApplyLUT(kodak_portra)` → `ApplyGrain(amount=0.3)` → `AdjustVignette(-0.2)` |
| "修复皮肤瑕疵" | 皮肤修饰 | `FaceDetect` → `FaceRetouch(smooth=0.5, blemish_remove=true)` |
| "增强蓝色通道对比度" | 曲线调整 | `AdjustToneCurve(blue, S-curve)` |

---

## 11. 多线程与多进程架构

### 10.1 线程模型

借鉴 Figma 的 WASM Worker 架构和 Photoshop Web 的 pthread 模型，适配 egui + wgpu 的纯 Rust 架构：

```
┌──────────────────────────────────────────────────────────────┐
│ 线程架构                                                      │
│                                                               │
│  主线程                                                       │
│  ├─ egui UI 渲染（1-2ms/帧）                                  │
│  ├─ wgpu 视口渲染                                             │
│  └─ 用户输入处理                                              │
│                                                               │
│  引擎线程池（Rust rayon）                                     │
│  ├─ Worker 0：像素管线（曝光、色彩等）                         │
│  ├─ Worker 1：像素管线（并行瓦片处理）                         │
│  ├─ Worker 2：图层合成                                        │
│  ├─ Worker 3：文件 I/O（解码/编码）                            │
│  └─ Worker N：根据 CPU 核心数自动扩展                          │
│                                                               │
│  AI 线程池（专用）                                            │
│  ├─ Worker 0：ONNX 推理（分割）                               │
│  ├─ Worker 1：ONNX 推理（人脸检测）                            │
│  └─ Worker 2：蒙版后处理                                      │
│                                                               │
│  Agent 线程（异步）                                           │
│  └─ LLM API 调用（异步 I/O，非阻塞）                          │
│                                                               │
│  GPU（wgpu）                                                  │
│  ├─ 视口渲染（Vulkan/Metal/DX12/OpenGL）                      │
│  └─ 计算着色器（重度图像处理操作）                              │
└──────────────────────────────────────────────────────────────┘
```

### 10.2 Rust 端并行处理

```rust
use rayon::prelude::*;

// 跨瓦片并行像素处理
pub fn process_tiles_parallel(
    image: &mut ImageBuffer,
    adjustments: &AdjustmentStack,
    tiles: &[Tile],
) {
    tiles.par_iter().for_each(|tile| {
        let region = tile.to_region();
        let pixels = image.region_mut(region);
        
        // 对此瓦片应用调整栈
        for adjustment in &adjustments.stack {
            adjustment.apply_to_region(pixels, region);
        }
    });
}

// 并行图层合成
pub fn composite_layers_parallel(
    layers: &[Layer],
    viewport: Rect,
) -> ImageBuffer {
    // 每个图层可以独立渲染（然后合成）
    let rendered: Vec<_> = layers.par_iter()
        .filter(|l| l.visible && l.intersects(viewport))
        .map(|l| render_layer(l, viewport))
        .collect();
    
    // 合成必须是顺序的（从下到上）
    let mut result = ImageBuffer::new(viewport.size());
    for layer_buf in rendered {
        composite_over(&mut result, &layer_buf);
    }
    result
}
```

### 10.3 AI 推理线程

```rust
use std::sync::Arc;
use tokio::sync::Semaphore;

pub struct AIEngine {
    // 限制并发 GPU 推理以避免 VRAM 耗尽
    gpu_semaphore: Arc<Semaphore>,
    
    // AI 专用运行时（不会阻塞引擎线程）
    ai_runtime: tokio::runtime::Runtime,
}

impl AIEngine {
    pub async fn segment(&self, image: &ImageBuffer) -> Result<SegmentationResult> {
        let _permit = self.gpu_semaphore.acquire().await?;
        
        // 在专用 AI 线程池中运行推理
        let image = image.clone();
        self.ai_runtime.spawn_blocking(move || {
            let session = ort::SessionBuilder::new()?
                .with_execution_providers([
                    CUDAExecutionProvider::default().build(),
                    CPUExecutionProvider::default().build(),
                ])?
                .commit_from_file("models/deeplabv3.onnx")?;
            
            // 预处理、运行、后处理
            let input = preprocess_image(&image, 512, 512);
            let outputs = session.run(ort::inputs![input]?;
            postprocess_segmentation(&outputs, image.dimensions())
        }).await?
    }
}
```

### 10.4 进程级隔离（可选）

为实现最大稳定性，AI 模型可以在独立进程中运行：

```
┌─────────────────┐     IPC      ┌─────────────────┐
│ 主进程           │ ◄──────────► │ AI Worker 进程   │
│ (egui + 引擎)    │   Unix sock  │ (ONNX Runtime)   │
│                  │   或命名管道  │                   │
│  - UI 渲染       │              │  - 模型加载       │
│  - 图像编辑      │              │  - 推理           │
│  - 合成          │              │  - GPU 内存       │
└─────────────────┘              └─────────────────┘

优势：
  - AI 崩溃不会导致编辑器崩溃
  - 独立的 GPU 内存空间
  - 可独立重启 AI 进程
  - 模型内存不会碎片化编辑器堆

代价：
  - 每次推理 ~1-5ms IPC 开销
  - 更复杂的错误处理
  - 进程管理复杂度
```

### 10.5 线程模型总览

```
┌──────────────────────────────────────────────────────────────┐
│ 线程架构（单一进程）                                           │
│                                                               │
│  主线程                                                       │
│  ├─ egui UI 渲染（1-2ms/帧）                                  │
│  ├─ wgpu 视口渲染                                             │
│  ├─ 用户输入处理                                              │
│  └─ 状态管理                                                  │
│                                                               │
│  引擎线程池（rayon）                                          │
│  ├─ Worker 0-N：像素管线并行处理                              │
│  └─ Worker 3：文件 I/O（解码/编码）                           │
│                                                               │
│  AI 线程池（tokio）                                           │
│  ├─ Worker 0：ONNX 推理（分割）                               │
│  ├─ Worker 1：ONNX 推理（人脸检测）                            │
│  └─ Worker 2：蒙版后处理                                      │
│                                                               │
│  Agent 线程（tokio async）                                    │
│  └─ LLM API 调用（异步 I/O，非阻塞）                          │
│                                                               │
│  GPU（wgpu）                                                  │
│  ├─ 视口渲染（Vulkan/Metal/DX12/OpenGL）                      │
│  └─ 计算着色器（重度图像处理操作）                              │
└──────────────────────────────────────────────────────────────┘
```

---

## 12. 数据流与内存模型

### 11.1 命令流（用户操作 → 渲染结果）

```
┌──────────────────────────────────────────────────────────────┐
│ 数据流：调整曝光滑块                                           │
│                                                               │
│  1. egui UI                                                   │
│     └─ Slider 响应 → 直接调用 engine.adjust_exposure(ev: 1.2)│
│                                                               │
│  2. 引擎（同一进程，函数调用，零开销）                          │
│     └─ 更新调整栈                                             │
│     └─ 标记受影响瓦片为脏                                     │
│                                                               │
│  3. 预览渲染（并行，rayon）                                    │
│     └─ 以预览分辨率渲染脏瓦片                                 │
│     └─ 每个瓦片：通过 GPU 着色器应用完整调整栈                 │
│     └─ 结果直接写入 wgpu 纹理（零拷贝）                       │
│                                                               │
│  4. wgpu 视口                                                  │
│     └─ 纹理已更新，直接渲染到屏幕                             │
│     └─ 总延迟：<5ms                                           │
│                                                               │
│  5. 全分辨率渲染（后台线程）                                   │
│     └─ 排队全分辨率渲染                                       │
│     └─ 完成后更新缓存                                         │
│     └─ 总计：~100-200ms（非阻塞）                             │
└──────────────────────────────────────────────────────────────┘
```

### 11.2 引擎 API（直接函数调用）

```rust
// ── 引擎 API（UI 层直接调用）────────────────────────────────

impl ImageEngine {
    // 图像操作
    pub fn load_image(&mut self, path: &Path) -> Result<()>;
    pub fn apply_adjustment(&mut self, id: AdjustmentId, params: AdjustmentParams);
    pub fn remove_adjustment(&mut self, id: AdjustmentId);
    pub fn reorder_adjustments(&mut self, order: &[AdjustmentId]);
    
    // 图层操作
    pub fn add_layer(&mut self, kind: LayerKind, position: usize);
    pub fn remove_layer(&mut self, id: LayerId);
    pub fn set_layer_properties(&mut self, id: LayerId, props: LayerProperties);
    
    // AI 操作（异步，后台线程执行）
    pub async fn run_segmentation(&self, model: SegModel) -> Result<Vec<ClassMask>>;
    pub async fn detect_faces(&self) -> Result<Vec<FaceDetection>>;
    pub async fn auto_enhance(&self) -> Result<AdjustmentStack>;
    
    // Agent 操作（异步，后台线程执行）
    pub async fn agent_request(&self, input: &str) -> Result<AgentResult>;
    
    // 视口
    pub fn set_viewport(&mut self, x: f64, y: f64, zoom: f64);
    pub fn get_dirty_tiles(&self) -> Vec<TileCoord>;
    
    // 文件
    pub fn save(&self, path: &Path) -> Result<()>;
    pub fn export(&self, path: &Path, format: ExportFormat, quality: u8) -> Result<()>;
    
    // 渲染（直接返回 GPU 纹理 ID）
    pub fn render_tile(&mut self, coord: TileCoord, device: &wgpu::Device) -> wgpu::Texture;
    pub fn get_preview_texture(&self) -> Option<wgpu::TextureView>;
}
```

### 11.3 内存模型（零拷贝）

```
┌──────────────────────────────────────────────────────────────┐
│ 内存模型：单一进程，共享内存                                    │
│                                                               │
│  ┌──────────────┐    直接引用    ┌──────────────────────────┐│
│  │ egui UI      │ ◄────────────► │ ImageEngine              ││
│  │              │    零拷贝      │  - 原始图像（&[u8]）      ││
│  │  - 滑块值    │               │  - 调整栈                 ││
│  │  - 面板状态  │               │  - 图层数据               ││
│  └──────────────┘               │  - AI 蒙版               ││
│                                 └────────┬─────────────────┘│
│                                          │                    │
│                                          ▼                    │
│                                 ┌──────────────────────────┐│
│                                 │ wgpu 渲染管线             ││
│                                 │  - 纹理直接从引擎数据创建 ││
│                                 │  - 无序列化/反序列化      ││
│                                 │  - 无跨进程传输           ││
│                                 └──────────────────────────┘│
│                                                               │
│  与 Tauri 方案对比：                                           │
│  Tauri:  引擎 → 序列化 → IPC → 反序列化 → JS → WebGL → GPU   │
│  egui:   引擎 → wgpu 纹理 → GPU（零拷贝）                    │
└──────────────────────────────────────────────────────────────┘
```

---

## 13. 文档模型与文件格式

### 12.1 文档树

```
Document
├── metadata（元数据）
│   ├── version: "1.0"
│   ├── created: DateTime
│   ├── modified: DateTime
│   ├── color_space: sRGB | DisplayP3 | ProPhotoRGB
│   ├── bit_depth: 8 | 16 | 32
│   └── dimensions: (width, height)
│
├── original_image（原始图像）
│   ├── embedded: bool
│   ├── path: Option<PathBuf>      // 链接文件
│   ├── hash: SHA256               // 完整性校验
│   └── data: Option<Vec<u8>>      // 嵌入副本
│
├── adjustment_stack（调整栈）
│   ├── white_balance: WhiteBalance
│   ├── exposure: Exposure
│   ├── tone_curve: ToneCurve
│   ├── hsl: HslAdjustment
│   ├── color_grading: ColorGrading
│   ├── lut: Option<LutRef>
│   ├── sharpen: Sharpen
│   ├── denoise: Denoise
│   ├── vignette: Vignette
│   └── grain: Grain
│
├── layers（图层）
│   └── Layer[]
│       ├── id: UUID
│       ├── name: String
│       ├── kind: LayerKind
│       ├── visible: bool
│       ├── opacity: f32
│       ├── blend_mode: BlendMode
│       ├── mask: Option<Mask>
│       └── children: Option<Layer[]>
│
├── ai_state（AI 状态）
│   ├── segmentation_masks: HashMap<Class, Mask>
│   ├── face_detections: Vec<FaceDetection>
│   └── last_analysis: DateTime
│
├── presets（预设）
│   └── AppliedPreset[]
│       ├── preset_id: String
│       └── overrides: AdjustmentParams
│
└── history（历史记录）
    └── HistoryEntry[]
        ├── command: SerializedCommand
        ├── timestamp: DateTime
        └── snapshot_interval: bool
```

### 12.2 原生文件格式（.imgfull）

使用 MessagePack 的二进制格式，结构如下：

```
┌─────────────────────────────────────────────┐
│ .imgfull 文件布局                             │
│                                              │
│  [文件头：64 字节]                            │
│   - 魔数："IMGFULL\x00"                      │
│   - 版本：u32                                │
│   - 文件头大小：u32                           │
│   - 元数据偏移：u64                           │
│   - 图像数据偏移：u64                         │
│   - 图层偏移：u64                             │
│   - 历史记录偏移：u64                         │
│   - 校验和：u32                              │
│                                              │
│  [元数据段]                                   │
│   - MessagePack 编码的 DocumentMetadata       │
│                                              │
│  [原始图像段]                                 │
│   - 压缩（JPEG/WebP）或原始像素               │
│   - 可选：瓦片化以支持部分加载                │
│                                              │
│  [调整栈段]                                   │
│   - MessagePack 编码的 AdjustmentStack        │
│                                              │
│  [图层段]                                     │
│   - 图层树（MessagePack）                     │
│   - 每图层像素数据（压缩）                    │
│   - 每图层蒙版（RLE 压缩）                    │
│                                              │
│  [AI 状态段]                                  │
│   - 缓存的蒙版、人脸检测结果                  │
│                                              │
│  [历史记录段]                                 │
│   - 命令日志（MessagePack）                   │
│   - 周期性快照（压缩）                        │
│                                              │
│  [缩略图：JPEG，256×256]                      │
└─────────────────────────────────────────────┘
```

### 12.3 支持的导入/导出格式

| 格式 | 导入 | 导出 | 说明 |
|---|---|---|---|
| JPEG | 是 | 是 | 质量 1-100 |
| PNG | 是 | 是 | 8/16 位，透明度 |
| TIFF | 是 | 是 | 8/16/32 位，图层，ICC |
| WebP | 是 | 是 | 有损/无损 |
| PSD | 是 | 部分 | 图层、蒙版、调整 |
| RAW（CR2、NEF、ARW 等） | 是 | 否 | 通过 rawloader crate |
| DNG | 是 | 否 | Adobe Digital Negative |
| HEIF/HEIC | 是 | 是 | 通过 libheif 绑定 |
| AVIF | 是 | 是 | 通过 libavif 绑定 |
| .imgfull | 是 | 是 | 原生格式 |

---

## 14. 历史记录与撤销系统

### 13.1 命令模式与增量存储

借鉴 Photoshop Web 的方法：

```
┌──────────────────────────────────────────────────────────────┐
│ 历史记录架构                                                   │
│                                                               │
│  历史栈：                                                     │
│  ┌─────────────────────────────────────────────┐            │
│  │ 条目 0：加载图像                              │ ← 快照    │
│  │ 条目 1：AdjustExposure({ev: +1.0})           │            │
│  │ 条目 2：AdjustWhiteBalance({temp: +20})      │            │
│  │ 条目 3：CreateAIMask(sky)                    │ ← 快照    │
│  │ 条目 4：AdjustExposure({ev: -0.5}, mask=sky) │            │
│  │ 条目 5：ApplyLUT("portra")                   │            │
│  │ 条目 6：AdjustVignette({amount: -0.3})       │ ← 快照    │
│  │ ...                                          │            │
│  └─────────────────────────────────────────────┘            │
│                                                               │
│  存储：                                                       │
│  - 每个条目存储：命令 + 受影响区域                             │
│  - 每 N 个条目创建快照（完整状态缓存）                         │
│  - 撤销：弹出条目，从最近快照重新计算                          │
│  - 重做：向前推送条目                                         │
│  - 内存：增量存储 + 周期性快照                                 │
└──────────────────────────────────────────────────────────────┘
```

### 13.2 历史记录实现

```rust
pub struct History {
    entries: Vec<HistoryEntry>,
    cursor: usize,                    // 当前位置
    snapshot_interval: usize,         // 每 N 个条目创建完整快照
    snapshots: HashMap<usize, Snapshot>,
}

pub struct HistoryEntry {
    pub command: SerializedCommand,
    pub affected_region: Option<Rect>, // 用于像素级撤销
    pub timestamp: Instant,
    pub description: String,          // 人类可读的 "曝光 +1.0"
}

impl History {
    pub fn push(&mut self, entry: HistoryEntry) {
        // 截断所有重做条目
        self.entries.truncate(self.cursor + 1);
        self.entries.push(entry);
        self.cursor = self.entries.len() - 1;
        
        // 按间隔创建快照
        if self.cursor % self.snapshot_interval == 0 {
            self.create_snapshot(self.cursor);
        }
    }
    
    pub fn undo(&mut self) -> Option<&HistoryEntry> {
        if self.cursor > 0 {
            self.cursor -= 1;
            Some(&self.entries[self.cursor])
        } else {
            None
        }
    }
    
    pub fn redo(&mut self) -> Option<&HistoryEntry> {
        if self.cursor < self.entries.len() - 1 {
            self.cursor += 1;
            Some(&self.entries[self.cursor])
        } else {
            None
        }
    }
    
    fn create_snapshot(&mut self, index: usize) {
        // 捕获此时刻的完整文档状态
        // 存储在内存中或对大文档分页到磁盘
        let snapshot = Snapshot::capture_current_state();
        self.snapshots.insert(index, snapshot);
    }
    
    pub fn restore_to(&mut self, target: usize) -> Result<()> {
        // 查找目标之前的最近快照
        let nearest = self.snapshots.range(..=target).next_back();
        match nearest {
            Some((&snap_idx, snapshot)) => {
                snapshot.restore();
                // 从 snap_idx 重放到 target
                for i in (snap_idx + 1)..=target {
                    self.entries[i].command.apply()?;
                }
            }
            None => {
                // 从头重放
                for i in 0..=target {
                    self.entries[i].command.apply()?;
                }
            }
        }
        self.cursor = target;
        Ok(())
    }
}
```

### 13.3 内存管理

```
策略：每 10 个条目创建快照 + 重大操作时创建

内存预算：
  - 4K 图像快照：~33MB（未压缩）或 ~5MB（压缩）
  - 内存中最多 20 个快照：~100MB 压缩
  - 较旧快照：分页到磁盘（应用数据目录）

自动清理：
  - 超过 100 步的历史条目：丢弃像素增量
  - 保留命令日志以支持完整撤销
  - 内存压力时：将最旧快照驱逐到磁盘
```

---

## 15. 性能优化策略

### 14.1 渲染优化（借鉴 Figma）

| 技术 | 描述 | 影响 |
|---|---|---|
| **基于瓦片的渲染** | Canvas 分割为 256×256 瓦片 | 仅渲染可见 + 脏瓦片 |
| **视锥剔除** | 跳过屏幕外对象 | 按比例减少绘制调用 |
| **瓦片缓存** | GPU 纹理图集存储已渲染瓦片 | 避免重新渲染未变化区域 |
| **局部失效** | 仅标记变化的瓦片为脏 | 典型：每帧 1-5% 瓦片脏 |
| **LOD** | 缩小时降低分辨率 | 50% 缩放时减少 4 倍像素 |
| **批量绘制调用** | 将使用相同着色器的瓦片分组 | 最小化 wgpu 状态切换 |
| **时间切片** | 优先处理本地编辑而非后台 | 更好的感知响应速度 |

### 14.2 处理优化（借鉴 Photoshop Web）

| 技术 | 描述 | 影响 |
|---|---|---|
| **SIMD（SSE/AVX/NEON）** | 每周期处理 4-16 个像素 | 像素操作 3-4 倍加速 |
| **并行瓦片处理** | 跨 CPU 核心处理瓦片 | 随核心数线性扩展 |
| **预览分辨率** | 滑块拖动时使用 1/4 分辨率 | 减少 16 倍像素，60fps |
| **延迟全分辨率** | 滑块释放后全分辨率渲染 | 非阻塞用户体验 |
| **GPU 计算** | 重度滤镜在 GPU 上运行 | 卷积操作 10-100 倍加速 |
| **内存映射 I/O** | 通过 mmap/OPFS 处理大文件 | 无需完整加载 |

### 14.3 AI 优化

| 技术 | 描述 | 影响 |
|---|---|---|
| **模型量化** | INT8 代替 FP32 | 小 4 倍，快 2-3 倍 |
| **模型缓存** | 热模型保留在 GPU VRAM 中 | 无重载延迟 |
| **批量推理** | 一次处理多个瓦片 | 更好的 GPU 利用率 |
| **异步管线** | 后台线程推理 | UI 保持响应 |
| **结果缓存** | 缓存蒙版，跳过重新推理 | 即时重新显示 |

### 14.4 UI 线程性能铁律

> **血泪教训** — 2026-05-25 实际开发中踩坑

egui 是即时模式 GUI，每帧重绘。**任何在 UI 线程上的重复计算都会直接导致卡顿**。

#### 规则 1：禁止在 UI 线程做重计算

| 操作 | 正确做法 | 错误做法 |
|---|---|---|
| 图片加载/解码 | `std::thread::spawn` + `mpsc::channel` | 同步调用 `image::open` |
| 直方图计算 | 缓存结果，仅在图片变化时重算 | 每帧遍历全部像素 |
| 缩略图生成 | 后台线程 + 缓存 | 每帧 resize |
| AI 推理 | 后台线程池 | 同步等待 ONNX |
| 大数组遍历/统计 | 缓存 + 脏标记 | 每帧重新计算 |

#### 规则 2：用脏标记避免重复计算

```rust
// 正确：指针比较 O(1)，仅在数据变化时重算
let data_ptr = image_data.as_ptr() as usize;
if self.last_data_ptr != data_ptr {
    self.cached_result = expensive_compute(image_data);
    self.last_data_ptr = data_ptr;
}

// 错误：每帧都跑 expensive_compute
self.cached_result = expensive_compute(image_data);  // 60fps × 830万像素 = 灾难
```

#### 规则 3：后台加载模式

```rust
// 标准模式：std::thread + mpsc
let (tx, rx) = mpsc::channel();
std::thread::spawn(move || {
    let result = heavy_work();  // 解码、AI 推理等
    let _ = tx.send(result);
});

// UI 线程每帧 poll（非阻塞）
if let Ok(result) = rx.try_recv() {
    self.result = Some(result);
}
```

#### 已知的性能陷阱

| 陷阱 | 症状 | 修复 |
|---|---|---|
| `image::open` 在 UI 线程 | 打开大图时 UI 冻结 | 后台线程解码 |
| 直方图每帧重算 | 拖动滑块时卡顿 | 指针脏标记 + 缓存 |
| `ColorImage::from_rgba_unmultiplied` 每帧调用 | 大图时帧率下降 | 纹理缓存 + 脏检测 |
| 未缓存的 `egui::Image` 纹理 | 每帧重新上传 GPU | `TextureHandle` 缓存 |

### 14.5 内存优化

```
┌─────────────────────────────────────────────────────────────┐
│ 内存预算（目标：总计 4GB）                                    │
│                                                             │
│  应用代码：              ~200MB                             │
│  UI（egui + 资源）：      ~30MB                              │
│  GPU 纹理（瓦片）：       ~500MB  （VRAM，非系统内存）        │
│  原始图像：              ~33MB   （4K RGBA）                 │
│  工作缓冲区：            ~100MB  （2-3 个缓冲区）            │
│  调整缓存：              ~50MB   （预览分辨率）               │
│  AI 模型（已加载）：      ~300MB  （分割 + 人脸）             │
│  AI 推理缓冲区：         ~100MB                             │
│  历史快照：              ~200MB  （压缩，内存中）             │
│  文件 I/O 缓冲区：       ~50MB                              │
│  ─────────────────────────────────                          │
│  总计：                  ~1.6GB  （系统内存）                │
│                          ~500MB  （VRAM）                    │
│                                                             │
│  大文档（8K）：           ~2.5GB  （系统内存）                │
│                          ~1GB    （VRAM）                    │
└─────────────────────────────────────────────────────────────┘
```

---

## 16. 项目结构

### 15.1 目录布局

```
img-full/
├── src/                              # 全部 Rust 代码
│   ├── main.rs                       # 入口点（创建窗口，启动 egui）
│   ├── lib.rs                        # 库根
│   │
│   ├── ui/                           # egui UI 层
│   │   ├── mod.rs
│   │   ├── app.rs                    # 根布局，egui_dock 状态管理
│   │   ├── panels/
│   │   │   ├── mod.rs
│   │   │   ├── toolbar.rs            # 工具选择栏
│   │   │   ├── property_inspector.rs # 上下文敏感属性面板
│   │   │   ├── preset_browser.rs     # 预设库（网格布局）
│   │   │   ├── histogram.rs          # 实时直方图（egui 绘图 API）
│   │   │   ├── layers_panel.rs       # 图层管理（树视图）
│   │   │   ├── history_panel.rs      # 撤销/重做历史
│   │   │   └── agent_chat.rs         # 自然语言输入（文本框 + 消息列表）
│   │   ├── widgets/
│   │   │   ├── mod.rs
│   │   │   ├── color_picker.rs       # 自定义颜色选择器
│   │   │   ├── curve_editor.rs       # 曲线编辑器（自定义绘制）
│   │   │   ├── slider_group.rs       # 带标签的滑块组
│   │   │   └── image_grid.rs         # 预设/缩略图网格
│   │   ├── theme.rs                  # 主题定义（暗色/亮色/自定义）
│   │   └── state.rs                  # UI 状态管理
│   │
│   ├── viewport/                     # wgpu 视口渲染层
│   │   ├── mod.rs
│   │   ├── renderer.rs              # wgpu 渲染引擎
│   │   ├── tile_manager.rs          # 瓦片缓存与调度
│   │   ├── shaders/
│   │   │   ├── composite.wgsl       # 合成着色器（Porter-Duff）
│   │   │   ├── adjustment.wgsl      # 调整着色器（曝光、色彩等）
│   │   │   ├── lut.wgsl             # LUT 应用着色器
│   │   │   └── overlay.wgsl         # 叠加层着色器
│   │   ├── overlay.rs               # 叠加层绘制（选区、光标、蒙版）
│   │   ├── interaction.rs           # 平移/缩放/旋转交互
│   │   └── color_management.rs      # 色彩空间处理
│   │
│   ├── engine/                       # 图像处理引擎
│   │   ├── mod.rs
│   │   ├── api.rs                   # 引擎 API（供 UI 层调用）
│   │   ├── pipeline/
│   │   │   ├── mod.rs               # 管线编排
│   │   │   ├── exposure.rs          # 曝光、亮度、对比度
│   │   │   ├── color.rs             # 白平衡、色温、色调
│   │   │   ├── curves.rs            # 色调曲线（参数化 + 控制点）
│   │   │   ├── hsl.rs               # 色相/饱和度/明度
│   │   │   ├── lut.rs               # 3D LUT 应用
│   │   │   ├── sharpen.rs           # USM 锐化、细节
│   │   │   ├── denoise.rs           # 降噪
│   │   │   ├── vignette.rs          # 暗角效果
│   │   │   └── grain.rs             # 胶片颗粒
│   │   ├── compositor/
│   │   │   ├── mod.rs
│   │   │   ├── blend.rs             # 混合模式（26 种）
│   │   │   ├── porter_duff.rs       # Porter-Duff 算子
│   │   │   └── mask.rs              # 蒙版应用
│   │   └── color/
│   │       ├── mod.rs
│   │       ├── profile.rs           # ICC 配置文件处理
│   │       ├── spaces.rs            # sRGB、Display P3、ProPhoto RGB
│   │       └── convert.rs           # 色彩空间转换
│   │
│   ├── ai/                          # AI/ML 引擎
│   │   ├── mod.rs
│   │   ├── segmentation.rs          # 语义分割
│   │   ├── face.rs                  # 人脸检测与关键点
│   │   ├── portrait.rs              # 人像增强
│   │   └── models/
│   │       ├── loader.rs            # ONNX 模型加载
│   │       └── registry.rs          # 模型注册表
│   │
│   ├── agent/                       # Agent 系统
│   │   ├── mod.rs
│   │   ├── intent.rs                # 意图解析（LLM）
│   │   ├── planner.rs               # 操作规划
│   │   ├── executor.rs              # 元操作执行
│   │   └── meta_ops/
│   │       ├── mod.rs               # 元操作注册表
│   │       ├── adjust.rs            # 调整类元操作
│   │       ├── transform.rs         # 变换类元操作
│   │       ├── retouch.rs           # 修饰类元操作
│   │       └── mask_ops.rs          # 基于蒙版的元操作
│   │
│   ├── data/                        # 数据层
│   │   ├── document.rs              # 文档模型（树结构）
│   │   ├── layer.rs                 # 图层类型和属性
│   │   ├── history.rs               # 命令历史（撤销/重做）
│   │   ├── cache.rs                 # 瓦片缓存、缩略图缓存
│   │   ├── preset.rs                # 预设存储和管理
│   │   └── project.rs               # 项目文件 I/O
│   │
│   ├── format/                      # 文件格式处理器
│   │   ├── mod.rs
│   │   ├── psd.rs                   # PSD 读写
│   │   ├── raw.rs                   # RAW 相机文件
│   │   ├── project.rs               # .imgfull 格式
│   │   └── export.rs                # 导出处理器
│   │
│   └── utils/
│       ├── simd.rs                  # SIMD 像素操作
│       ├── tile.rs                  # 瓦片工具
│       ├── math.rs                  # 数学辅助
│       └── parallel.rs              # Rayon 辅助
│
├── models/                          # AI 模型文件
│   ├── deeplabv3_mobilenet.onnx     # 语义分割
│   ├── sam_vit_b.onnx               # Segment Anything
│   ├── face_detection.onnx          # 人脸检测
│   ├── face_landmarks.onnx          # 人脸关键点
│   └── nima.onnx                    # 图像质量
│
├── presets/                         # 内置预设
│   ├── film.json                    # 胶片模拟 LUT
│   ├── portrait.json                # 人像预设
│   └── landscape.json               # 风景预设
│
├── docs/                            # 文档
│   ├── architecture.md              # 本文档
│   ├── api.md                       # API 参考
│   └── development.md               # 开发指南
│
├── Cargo.toml
└── README.md
```

---

## 附录 A：架构决策记录

### ADR-001：选择 egui + wgpu 而非 Tauri
- **决策**：使用 egui + wgpu 作为 GUI 和渲染方案，放弃 Tauri
- **理由**：
  - 无 WebView，无 IPC 桥接，无序列化开销
  - 像素数据从引擎到 GPU 纹理零拷贝
  - 完整的 Vulkan/Metal/DX12/OpenGL 访问
  - SIMD、rayon、ONNX Runtime 全部直接调用
  - 单一进程，内存占用减半（无双份像素数据）
  - Graphite 编辑器已验证 egui 构建专业图形编辑器的可行性
- **权衡**：UI 开发效率低于 React，主题需要手动打磨，控件库不如 Qt 丰富

### ADR-002：选择 Rust 引擎而非 WASM
- **决策**：图像处理引擎使用原生 Rust，而非 WASM
- **理由**：完全访问线程（rayon）、SIMD（std::arch）、GPU（wgpu），无 WASM 内存限制
- **权衡**：引擎与 UI 在同一进程（优势：零拷贝；劣势：引擎崩溃影响 UI）

### ADR-003：视口选择 wgpu 而非 WebGL
- **决策**：wgpu 作为视口渲染器
- **理由**：统一的 Vulkan/Metal/DX12/OpenGL 抽象层，支持计算着色器，Rust 原生
- **权衡**：需要编写 WGSL 着色器（非 GLSL），wgpu API 比 WebGL 复杂

### ADR-004：AI 选择 ONNX Runtime
- **决策**：ONNX Runtime 作为推理引擎
- **理由**：跨平台，支持 CUDA/DirectML/CoreML/CPU，广泛的模型兼容性
- **权衡**：比专用运行时二进制更大；需要模型转换

### ADR-005：历史记录选择命令模式
- **决策**：命令模式 + 周期性快照
- **理由**：内存高效（增量存储），支持宏录制，匹配 Photoshop 模型
- **权衡**：撤销需要从快照重放；复杂命令需要仔细序列化

### ADR-006：停靠系统选择 egui_dock
- **决策**：使用 egui_dock 第三方 crate 提供停靠功能
- **理由**：支持拖拽停靠、标签页合并、拆分、浮动窗口、布局保存/恢复
- **权衡**：依赖第三方 crate，非 egui 核心功能

---

## 附录 B：性能目标

| 指标 | 目标 | 度量方式 |
|---|---|---|
| 应用冷启动 | <3s | 到可交互时间 |
| RAW 加载（4K） | <1s | 到可编辑时间 |
| 图像加载（4K JPEG） | <500ms | 到显示时间 |
| 滑块调整（预览） | <16ms | 拖动时 60fps |
| 全分辨率渲染（4K） | <200ms | 单次调整 |
| AI 分割（4K） | <500ms | GPU，CPU <2s |
| 人脸检测 | <100ms | 单张人脸 |
| 导出（4K JPEG） | <500ms | 质量 95 |
| 撤销/重做 | <50ms | 前进/后退一步 |
| 内存（4K 图像） | <2GB | 应用总内存 |

---

## 附录 C：参考资料

### 架构灵感
- [Keeping Figma Fast](https://www.figma.com/blog/keeping-figma-fast/) — 基于瓦片的渲染、时间切片
- [WebAssembly cut Figma's load time by 3x](https://www.figma.com/blog/webassembly-cut-figmas-load-time-by-3x/) — WASM 架构
- [How we built the Figma plugin system](https://www.figma.com/blog/how-we-built-the-figma-plugin-system/) — 沙箱设计
- [Real-time editing of ordered sequences](https://www.figma.com/blog/realtime-editing-of-ordered-sequences/) — 冲突解决
- [Photoshop on the Web](https://web.dev/articles/ps-on-the-web) — WASM 合成、OPFS、SIMD
- [W3C Compositing and Blending Level 1](https://www.w3.org/TR/compositing-1/) — Porter-Duff 合成规范

### 技术标准
- wgpu 规范
- WGSL 着色器语言
- ONNX Runtime 文档
- egui 文档
- egui_dock 文档
- MediaPipe 解决方案

---

## 17. 实施路线图

### Phase 1：核心渲染管线（最关键，3-4 个月）

**目标**：建立可工作的图像查看器 + 基本调整

```
┌──────────────────────────────────────────────────────────────┐
│ Phase 1 交付物                                                │
│                                                               │
│  ✅ egui + wgpu 应用骨架                                      │
│  ✅ RAW/图片加载（rawloader + image crate）                   │
│  ✅ Tile renderer（256×256 瓦片，LRU 缓存）                   │
│  ✅ GPU compositing（wgpu 渲染管线）                          │
│  ✅ 调整栈：曝光、对比度、高光/阴影、白平衡                    │
│  ✅ 色调曲线（RGB + 逐通道）                                  │
│  ✅ HSL 调整                                                  │
│  ✅ 基本蒙版（渐变、亮度范围）                                 │
│  ✅ 撤销/重做                                                 │
│  ✅ 导出（JPEG/PNG/TIFF）                                     │
│  ✅ egui_dock 停靠面板布局                                    │
│  ✅ 暗色主题                                                  │
│                                                               │
│  ❌ 不做：AI、Agent、Liquify、图层、高级蒙版                  │
└──────────────────────────────────────────────────────────────┘
```

**关键风险**：
- Tile cache 的 GPU/CPU 同步
- wgpu 渲染管线的正确性
- 色彩管理管线的 scene-linear 处理

### Phase 2：AI 分割 + 高级功能（2-3 个月）

**目标**：AI 驱动的选择性编辑

```
┌──────────────────────────────────────────────────────────────┐
│ Phase 2 交付物                                                │
│                                                               │
│  ✅ AI 语义分割（DeepLabV3+）                                 │
│  ✅ 人脸检测（MediaPipe Face）                                │
│  ✅ 基于 AI 蒙版的选择性调整                                  │
│  ✅ 天空替换                                                  │
│  ✅ 背景移除                                                  │
│  ✅ 3D LUT 应用                                               │
│  ✅ 锐化、降噪                                                │
│  ✅ 暗角、颗粒                                                │
│  ✅ 预设系统（加载/保存/浏览）                                 │
│  ✅ 色彩分级（阴影/中间调/高光）                               │
│  ✅ RAW 开发管线（demosaic、镜头校正）                         │
│  ✅ 软打样                                                    │
│                                                               │
│  ❌ 不做：Agent、Liquify、笔刷引擎                           │
└──────────────────────────────────────────────────────────────┘
```

**关键风险**：
- AI 模型的 VRAM 管理（与 wgpu 渲染竞争）
- ONNX Runtime 的 CUDA/DirectML 稳定性
- RAW 格式的广泛兼容性

### Phase 3：Agent + 智能编辑（2-3 个月）

**目标**：自然语言驱动的智能编辑

```
┌──────────────────────────────────────────────────────────────┐
│ Phase 3 交付物                                                │
│                                                               │
│  ✅ Agent 系统（LLM 意图解析 → 操作规划 → 执行）              │
│  ✅ 自然语言编辑（"把天空调暗"、"增强蓝色通道"）               │
│  ✅ 智能增强（NIMA 评分 → 参数预测）                          │
│  ✅ 人像增强（皮肤平滑、眼睛提亮）                             │
│  ✅ 批量处理                                                  │
│  ✅ 宏录制/回放                                               │
│                                                               │
│  ❌ 不做：Liquify、笔刷引擎、矢量绘图、文字                   │
└──────────────────────────────────────────────────────────────┘
```

**关键风险**：
- LLM 参数空间巨大，容易产生不合理结果
- 用户预期管理（"高级胶片感"到底是什么？）
- 可解释性（专业用户不接受"AI 瞎调"）

### 路线图总览

```
时间线：

Month 1-4:  ████████████████████  Phase 1（核心渲染管线）
Month 5-7:        ██████████████  Phase 2（AI + 高级功能）
Month 8-10:             ████████  Phase 3（Agent + 智能编辑）

里程碑：
  M1: 能加载 RAW 并显示
  M2: 能调整曝光/色彩并实时预览
  M3: 能导出编辑后的图片
  M4: 完整的调整栈 + 蒙版 + 停靠面板
  M5: AI 分割 + 选择性调整
  M6: 天空替换 + 背景移除
  M7: RAW 开发管线 + 预设系统
  M8: Agent 基础功能
  M9: 智能增强 + 批量处理
  M10: 完整 Agent + 宏系统
```

---

## 18. 难度评估

### 真正难度排序

```
难度从高到低：

  1. Tile/Cache/Render Graph     ████████████  极高
  2. 非破坏性管线                 ███████████   很高
  3. GPU 内存管理                 ██████████    高
  4. 色彩管理管线                 █████████     高
  5. RAW 开发管线                 ████████      高
  6. AI 模型生命周期              ███████       中高
  7. 撤销/重做系统                ██████        中
  8. egui UI + 停靠               █████         中
  9. Agent 系统                   ████          中低（demo 容易，产品化难）
```

### 各模块风险分析

| 模块 | 难度 | 风险 | 说明 |
|---|---|---|---|
| **Tile Cache** | 极高 | 多分辨率 mipmap、依赖图传播、GPU/CPU 同步、VRAM 淘汰 |
| **非破坏性管线** | 很高 | 参数化调整栈、局部重算、缓存失效策略 |
| **GPU 内存管理** | 高 | wgpu 纹理 + AI 模型 + 帧缓冲竞争，RTX 3060 只有 12GB |
| **色彩管理** | 高 | scene-linear、tone mapping、HDR、ACES 流程 |
| **RAW 开发** | 高 | demosaic、镜头校正、高光恢复、格式兼容性 |
| **AI 模型** | 中高 | ONNX Runtime 的 CUDA/DirectML 差异、动态 shape、模型大小 |
| **撤销/重做** | 中 | 命令模式 + 周期快照，delta 存储 |
| **egui UI** | 中 | 即时模式适合工具 UI，但大型复杂 UI 维护成本高 |
| **Agent** | 中低 | demo 容易，但参数空间巨大、用户预期模糊、可解释性差 |

### 关键技术债务

| 债务 | 影响 | 建议 |
|---|---|---|
| egui 文本系统弱 | 富文本、IME、高级排版受限 | Phase 1 可接受，后续考虑集成 cosmic-text |
| egui_dock 生态一般 | 复杂 workspace 布局受限 | 可接受，Lightroom 型 UI 复杂度有限 |
| 即时模式 UI 维护成本 | 大型 UI 代码量指数增长 | 保持 UI 简洁，避免过度设计 |
| ONNX Runtime 不稳定 | CUDA provider 脆弱 | 推理进程独立，崩溃不影响主进程 |

---

## 附录 F：核心模块详细设计

### F.1 Render Graph（渲染图）

> **难度：极高** — 决定整个系统能否实时工作

#### 渲染图架构

```
┌──────────────────────────────────────────────────────────────┐
│ Render Graph 架构                                             │
│                                                               │
│  调整栈（Linear Stack，非 DAG）                               │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ Node: WhiteBalance                                  │     │
│  │  Input:  raw_tile                                   │     │
│  │  Output: wb_tile                                    │     │
│  │  Cache:  GPU texture (key: tile_id + wb_params_hash)│     │
│  ├─────────────────────────────────────────────────────┤     │
│  │ Node: Exposure                                      │     │
│  │  Input:  wb_tile                                    │     │
│  │  Output: exp_tile                                   │     │
│  │  Cache:  GPU texture (key: tile_id + exp_params_hash)│    │
│  ├─────────────────────────────────────────────────────┤     │
│  │ Node: ToneCurve                                     │     │
│  │  Input:  exp_tile                                   │     │
│  │  Output: curve_tile                                 │     │
│  │  Cache:  GPU texture                                │     │
│  ├─────────────────────────────────────────────────────┤     │
│  │ Node: HSL                                           │     │
│  │  Input:  curve_tile                                 │     │
│  │  Output: hsl_tile                                   │     │
│  │  Cache:  GPU texture                                │     │
│  ├─────────────────────────────────────────────────────┤     │
│  │ Node: LUT                                           │     │
│  │  Input:  hsl_tile                                   │     │
│  │  Output: lut_tile                                   │     │
│  │  Cache:  GPU texture (LUT 纹理复用)                 │     │
│  ├─────────────────────────────────────────────────────┤     │
│  │ Node: MaskCompositor                                │     │
│  │  Input:  lut_tile + mask_tile                       │     │
│  │  Output: masked_tile                                │     │
│  │  Cache:  GPU texture                                │     │
│  ├─────────────────────────────────────────────────────┤     │
│  │ Node: Sharpen                                       │     │
│  │  Input:  masked_tile                                │     │
│  │  Output: final_tile                                 │     │
│  │  Cache:  GPU texture                                │     │
│  └─────────────────────────────────────────────────────┘     │
│                                                               │
│  调度策略：                                                   │
│  - 脏标记从变更节点向后传播                                   │
│  - 未变化节点跳过执行，直接返回缓存                           │
│  - 支持 preview/standard/export 三种分辨率模式               │
└──────────────────────────────────────────────────────────────┘
```

#### 脏标记传播

```
用户修改 Exposure 参数：

  WhiteBalance ──[clean]──► 使用缓存
       │
       ▼
  Exposure ──[DIRTY]──► 重新计算
       │
       ▼
  ToneCurve ──[DIRTY by propagation]──► 重新计算
       │
       ▼
  HSL ──[DIRTY by propagation]──► 重新计算
       │
       ▼
  LUT ──[DIRTY by propagation]──► 重新计算
       │
       ▼
  MaskCompositor ──[DIRTY by propagation]──► 重新计算
       │
       ▼
  Sharpen ──[DIRTY by propagation]──► 重新计算
```

#### RenderNode 定义

```rust
pub trait RenderNode {
    /// 节点名称（用于调试和缓存键）
    fn name(&self) -> &str;
    
    /// 输入资源描述
    fn inputs(&self) -> Vec<ResourceDesc>;
    
    /// 输出资源描述
    fn outputs(&self) -> Vec<ResourceDesc>;
    
    /// 执行渲染
    fn execute(&self, ctx: &mut RenderContext, inputs: &[Resource], outputs: &mut [Resource]);
    
    /// 参数是否变化（用于脏检测）
    fn params_changed(&self, other: &dyn RenderNode) -> bool;
    
    /// 缓存键（基于参数哈希）
    fn cache_key(&self) -> u64;
}

pub struct RenderContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub tile_coord: TileCoord,
    pub resolution: Resolution,  // Preview / Standard / Export
}

pub enum Resource {
    GpuTexture(wgpu::Texture),
    CpuBuffer(Vec<u8>),
}
```

---

### F.2 Cache System（缓存系统）

> **难度：极高** — 决定编辑是否流畅

#### 多级缓存架构

```
┌──────────────────────────────────────────────────────────────┐
│ 多级缓存系统                                                   │
│                                                               │
│  Level 1: GPU Texture Cache（VRAM）                           │
│  ┌─────────────────────────────────────────────────────┐     │
│  │  - 每个 RenderNode 输出的 tile 纹理                  │     │
│  │  - 键：tile_id + node_id + params_hash              │     │
│  │  - 淘汰策略：LRU + 优先级（可见 > 不可见）           │     │
│  │  - 上限：VRAM 的 60%（预留 40% 给渲染 + AI）        │     │
│  └─────────────────────────────────────────────────────┘     │
│                                                               │
│  Level 2: CPU Tile Cache（系统内存）                           │
│  ┌─────────────────────────────────────────────────────┐     │
│  │  - GPU 淘汰的 tile 降级到 CPU                        │     │
│  │  - 压缩存储（BC7/ASTC 块压缩格式）                   │     │
│  │  - 上限：系统内存的 20%                              │     │
│  └─────────────────────────────────────────────────────┘     │
│                                                               │
│  Level 3: Mip Cache（多分辨率）                                │
│  ┌─────────────────────────────────────────────────────┐     │
│  │  - 每个 tile 的 mip pyramid（1/2, 1/4, 1/8）        │     │
│  │  - 缩小时使用低 mip，避免 aliasing                   │     │
│  │  - 与主 tile 共享生命周期                            │     │
│  └─────────────────────────────────────────────────────┘     │
│                                                               │
│  Level 4: Preview Cache（预览）                                │
│  ┌─────────────────────────────────────────────────────┐     │
│  │  - 整图低分辨率预览（1/8 或 1/16）                   │     │
│  │  - 滑块拖动时使用预览缓存                            │     │
│  │  - 松手后触发全分辨率渲染                            │     │
│  └─────────────────────────────────────────────────────┘     │
│                                                               │
│  Level 5: Export Cache（导出）                                 │
│  ┌─────────────────────────────────────────────────────┐     │
│  │  - 全分辨率渲染结果缓存                              │     │
│  │  - 相同参数导出复用                                  │     │
│  │  - 存储在临时文件（大图不适合内存）                   │     │
│  └─────────────────────────────────────────────────────┘     │
└──────────────────────────────────────────────────────────────┘
```

#### Tile 状态机

```
┌─────────┐    请求     ┌──────────┐   渲染完成   ┌───────────┐
│  Empty  │ ──────────► │ Pending  │ ──────────► │ Ready(GPU) │
└─────────┘             └──────────┘              └─────┬─────┘
     ▲                                                  │
     │                                                  │ VRAM 淘汰
     │                                                  ▼
     │                                           ┌───────────┐
     │                                           │ Ready(CPU) │
     │                                           └─────┬─────┘
     │                                                  │
     │                                                  │ 内存淘汰
     │                                                  ▼
     └─────────────────────────────────────────────────────────
                                                          Evicted
```

#### 脏传播规则

```rust
pub struct CacheManager {
    gpu_cache: LruCache<CacheKey, GpuTexture>,
    cpu_cache: LruCache<CacheKey, CompressedTile>,
    mip_cache: LruCache<CacheKey, MipPyramid>,
    preview_cache: PreviewCache,
}

impl CacheManager {
    /// 当某个 node 的参数变化时，标记所有依赖它的 tile 为脏
    pub fn invalidate_from(&mut self, node_id: NodeId, tile_ids: &[TileCoord]) {
        for tile_id in tile_ids {
            // 从此节点开始，向后所有节点的缓存都失效
            for node in self.render_graph.nodes_from(node_id) {
                let key = CacheKey::new(*tile_id, node.id(), node.params_hash());
                self.gpu_cache.remove(&key);
                self.cpu_cache.remove(&key);
            }
        }
    }
    
    /// 获取 tile，优先 GPU，其次 CPU，最后重新渲染
    pub fn get_tile(&mut self, key: &CacheKey) -> Option<GpuTexture> {
        // L1: GPU
        if let Some(tex) = self.gpu_cache.get(key) {
            return Some(tex.clone());
        }
        // L2: CPU → 上传到 GPU
        if let Some(compressed) = self.cpu_cache.get(key) {
            let tex = self.upload_to_gpu(compressed);
            self.gpu_cache.put(key.clone(), tex.clone());
            return Some(tex);
        }
        // L3: 重新渲染
        None
    }
}
```

#### VRAM 预算管理

```
┌─────────────────────────────────────────────────────────────┐
│ VRAM 预算（以 RTX 3060 12GB 为例）                           │
│                                                             │
│  wgpu 渲染管线：        ~500MB                              │
│  Tile GPU Cache：       ~4GB   （可动态调整）                │
│  AI 模型（ORT CUDA）：   ~1GB   （按需加载/卸载）            │
│  AI 推理缓冲区：        ~500MB                              │
│  帧缓冲 + 叠加层：      ~200MB                              │
│  ─────────────────────────────                              │
│  总计：                 ~6.2GB                              │
│  预留：                 ~5.8GB （安全余量）                  │
│                                                             │
│  动态调整策略：                                              │
│  - VRAM 使用 > 80%：触发 tile 淘汰                          │
│  - VRAM 使用 > 90%：暂停 AI 推理                            │
│  - AI 推理前：预估所需 VRAM，不足时先淘汰 tile              │
└─────────────────────────────────────────────────────────────┘
```

---

### F.3 Color Pipeline 详细设计

> **难度：高** — 专业软件的核心差异点

#### 完整色彩管线

```
┌──────────────────────────────────────────────────────────────┐
│ 完整色彩管线（Display Transform Pipeline）                    │
│                                                               │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 1. RAW Decode                                       │     │
│  │    输出：Camera RGB（非线性，相机特定色域）           │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 2. Camera → XYZ（相机标定矩阵）                      │     │
│  │    使用 DNG 色彩矩阵或自定义 ICC                     │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 3. XYZ → Scene Linear Working Space                  │     │
│  │    选择：ProPhoto RGB (D50) 或 ACEScg (D60)         │     │
│  │    线性光、场景参考、最大色域                         │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 4. 调整栈（在此空间执行）                             │     │
│  │    所有调整在线性光下数学正确                         │     │
│  │    曝光 = 乘法，曲线 = 逐点映射                      │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 5. Tone Mapping（色调映射）                           │     │
│  │    Scene Linear → Display Referred                    │     │
│  │    ACES / Reinhard / 自定义曲线                       │     │
│  │    HDR 内容：保留高光细节                             │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 6. Working → Display Color Space                     │     │
│  │    ProPhoto → sRGB / Display P3 / Rec.2020          │     │
│  │    应用显示器 ICC 配置文件                            │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 7. Gamma / EOTF（电光转换函数）                       │     │
│  │    sRGB: gamma 2.2                                   │     │
│  │    Display P3: gamma 2.2                             │     │
│  │    HDR: PQ (ST 2084) 或 HLG                          │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│         Monitor Output                                        │
│                                                               │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 8. Soft Proofing（软打样，可选）                      │     │
│  │    模拟打印机输出                                     │     │
│  │    加载打印机 ICC                                     │     │
│  │    色域映射（Perceptual / Relative Colorimetric）    │     │
│  │    叠加显示在视口上                                   │     │
│  └─────────────────────────────────────────────────────┘     │
└──────────────────────────────────────────────────────────────┘
```

#### 色彩空间转换（WGSL）

```wgsl
// XYZ → sRGB（D65 白点）
fn xyz_to_srgb(xyz: vec3<f32>) -> vec3<f32> {
    let m = mat3x3<f32>(
         3.2406, -1.5372, -0.4986,
        -0.9689,  1.8758,  0.0415,
         0.0557, -0.2040,  1.0570
    );
    let linear = m * xyz;
    // sRGB gamma
    return select(
        12.92 * linear,
        1.055 * pow(linear, vec3<f32>(1.0/2.4)) - 0.055,
        linear > vec3<f32>(0.0031308)
    );
}

// ACES 色调映射
fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return saturate((x * (a * x + b)) / (x * (c * x + d) + e));
}
```

---

### F.4 AI Process Boundary（AI 进程隔离）

> **难度：中高** — 稳定性关键

#### 进程架构

```
┌──────────────────────────────────────────────────────────────┐
│ 进程隔离架构                                                   │
│                                                               │
│  ┌──────────────────────┐     Unix Socket / Named Pipe       │
│  │ 主进程               │ ◄──────────────────────────────────►│
│  │ (egui + wgpu + 引擎) │                                     │
│  │                      │     协议：MessagePack over IPC      │
│  │  - UI 渲染           │                                     │
│  │  - 图像处理          │     消息类型：                       │
│  │  - Tile 管理         │       - SegmentRequest/Response     │
│  │  - 色彩管理          │       - FaceDetectRequest/Response  │
│  │  - 文件 I/O          │       - ModelLoadRequest            │
│  └──────────┬───────────┘       - HealthCheck                 │
│             │                      - Shutdown                  │
│             │                                                  │
│             │ Shared Memory (大块像素数据)                     │
│             │                                                  │
│  ┌──────────▼───────────┐                                     │
│  │ AI Worker 进程       │                                     │
│  │ (ONNX Runtime)       │                                     │
│  │                      │                                     │
│  │  - 模型加载/卸载     │                                     │
│  │  - 推理执行          │                                     │
│  │  - GPU 显存管理      │                                     │
│  │  - 后处理            │                                     │
│  └──────────────────────┘                                     │
│                                                               │
│  崩溃恢复：                                                   │
│  - 主进程定期 HealthCheck                                     │
│  - AI 进程崩溃 → 自动重启 → 重新加载模型                     │
│  - 用户无感知（推理请求排队等待）                              │
└──────────────────────────────────────────────────────────────┘
```

#### IPC 协议

```rust
// AI Worker 进程消息
#[derive(Serialize, Deserialize)]
enum AiRequest {
    Segment { image_id: u64, model: SegModel },
    FaceDetect { image_id: u64 },
    AutoEnhance { image_id: u64 },
    LoadModel { model_path: PathBuf },
    UnloadModel { model_id: String },
    HealthCheck,
    Shutdown,
}

#[derive(Serialize, Deserialize)]
enum AiResponse {
    SegmentationComplete { masks: Vec<ClassMask> },
    FacesDetected { faces: Vec<FaceDetection> },
    EnhancementParams { params: AdjustmentStack },
    ModelLoaded { model_id: String },
    Ack,
    Error { message: String },
}

// 大块数据通过共享内存传递
pub struct SharedMemory {
    handle: ShmemHandle,
    size: usize,
}
```

---

### F.5 Export Pipeline（导出管线）

> **难度：中** — 专业用户的核心需求

#### 导出流程

```
┌──────────────────────────────────────────────────────────────┐
│ 导出管线                                                       │
│                                                               │
│  用户点击"导出"                                                │
│       │                                                       │
│       ▼                                                       │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 1. 确定导出参数                                     │     │
│  │    - 格式：JPEG / PNG / TIFF / WebP / AVIF          │     │
│  │    - 色彩空间：sRGB / Display P3 / ProPhoto RGB     │     │
│  │    - 位深度：8-bit / 16-bit                         │     │
│  │    - 质量：JPEG 1-100, WebP lossy/lossless         │     │
│  │    - ICC 配置文件：嵌入 / 不嵌入                     │     │
│  │    - 分辨率：原始 / 自定义                          │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 2. 全分辨率渲染                                      │     │
│  │    - 遍历所有 tile，应用完整调整栈                   │     │
│  │    - 使用 Export Cache（如存在且参数未变）            │     │
│  │    - 并行渲染：rayon 跨 tile 并行                    │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 3. 色彩空间转换                                      │     │
│  │    - Working Space → 目标色彩空间                    │     │
│  │    - 应用 ICC 配置文件                               │     │
│  │    - 嵌入 ICC 到输出文件                             │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 4. 编码                                              │     │
│  │    - JPEG: turbo-jpeg (SIMD 加速)                    │     │
│  │    - PNG: oxipng (Rust 原生)                         │     │
│  │    - TIFF: tiff crate (支持 16-bit, LZW 压缩)       │     │
│  │    - WebP: libwebp bindings                          │     │
│  │    - AVIF: libavif bindings                          │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│  ┌─────────────────────────────────────────────────────┐     │
│  │ 5. EXIF 元数据                                       │     │
│  │    - 保留原始 EXIF（相机信息、GPS、时间）            │     │
│  │    - 写入编辑历史（可选）                            │     │
│  │    - 写入 ICC 配置文件引用                           │     │
│  └──────────────┬──────────────────────────────────────┘     │
│                 │                                              │
│                 ▼                                              │
│         输出文件                                              │
└──────────────────────────────────────────────────────────────┘
```

#### 批量导出

```rust
pub struct ExportJob {
    pub source_paths: Vec<PathBuf>,
    pub preset: ExportPreset,
    pub output_dir: PathBuf,
    pub naming_pattern: String,  // "{original}_{preset}_{date}"
}

pub struct ExportPreset {
    pub format: ExportFormat,
    pub quality: u8,
    pub color_space: ColorSpace,
    pub bit_depth: BitDepth,
    pub embed_icc: bool,
    pub max_dimension: Option<u32>,
    pub sharpen_for_web: bool,
}

impl ExportJob {
    pub fn execute(&self, engine: &ImageEngine, progress: &ProgressCallback) -> Result<()> {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(num_cpus::get() / 2)  // 导出不占满所有核心
            .build()?;
        
        pool.install(|| {
            self.source_paths.par_iter().enumerate().for_each(|(i, path)| {
                // 加载 → 应用调整 → 色彩转换 → 编码 → 写入
                let result = engine.export_single(path, &self.preset, &self.output_dir);
                progress.report(i, result);
            });
        });
        
        Ok(())
    }
}
```

#### 导出格式支持矩阵

| 格式 | 8-bit | 16-bit | HDR | ICC 嵌入 | 压缩 | Phase |
|---|---|---|---|---|---|---|
| JPEG | ✅ | ❌ | ❌ | ✅ | 有损 | 1 |
| PNG | ✅ | ✅ | ❌ | ✅ | 无损 | 1 |
| TIFF | ✅ | ✅ | ❌ | ✅ | LZW/ZIP | 1 |
| WebP | ✅ | ❌ | ❌ | ❌ | 有损/无损 | 2 |
| AVIF | ✅ | ❌ | ✅ | ✅ | AV1 | 2 |
| EXR | ✅ | ✅ | ✅ | ✅ | DWAA/ZIP | 3 |
