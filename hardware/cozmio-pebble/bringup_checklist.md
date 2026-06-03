# Cozmio Pebble D1 台架点亮清单

当前阶段只做电子和固件，不做外壳收敛。

## 第一轮接线

只接这些：

- ESP32-S3 板子。
- 主交互按键。
- 隐私拨键。
- RGB LED。
- 震动马达 + 驱动管。
- USB 串口。

先不接：

- INMP441。
- microSD。
- 电池充电模块。
- 扩展触点。

## 第一轮验收

串口能看到：

- `session_started`
- `privacy_audio_enabled`
- `privacy_audio_disabled`
- `mark_pressed`
- `record_toggle_pressed`
- `approve_pressed`
- `session_end_requested`
- `battery_status`

硬件能看到：

- 隐私打开：绿灯。
- 隐私关闭：红灯。
- 单击：白灯短闪 + 短震。
- 双击：蓝灯 + 双短震。
- 长按：蓝灯 + 长震。
- 超长按：黄灯 + 更长震。

## 第二轮接线

第一轮过了以后再接：

- INMP441。
- microSD。
- LiPo + 充电模块。
- 电池 ADC 分压。

## 不做的事

这个阶段不做：

- 外壳精修。
- PCB。
- 低功耗。
- 语音识别。
- 桌面端同步。

先把台架事件闭环跑稳。

