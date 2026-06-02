# 生成 Cozmio Pebble D1 可装配外壳 V1。
# 输出 STL 可直接导入 Bambu Studio。

from __future__ import annotations

from pathlib import Path
import math

import numpy as np
import trimesh


输出目录 = Path(__file__).resolve().parent / "out"


def 圆角矩形点(宽: float, 高: float, 半径: float, 每角段数: int = 18) -> list[tuple[float, float]]:
    半径 = min(半径, 宽 / 2 - 0.1, 高 / 2 - 0.1)
    点: list[tuple[float, float]] = []
    圆心 = [
        (宽 / 2 - 半径, 高 / 2 - 半径),
        (-宽 / 2 + 半径, 高 / 2 - 半径),
        (-宽 / 2 + 半径, -高 / 2 + 半径),
        (宽 / 2 - 半径, -高 / 2 + 半径),
    ]
    角度 = [
        (0, math.pi / 2),
        (math.pi / 2, math.pi),
        (math.pi, math.pi * 1.5),
        (math.pi * 1.5, math.pi * 2),
    ]
    for (cx, cy), (a0, a1) in zip(圆心, 角度):
        for i in range(每角段数 + 1):
            a = a0 + (a1 - a0) * i / 每角段数
            点.append((cx + math.cos(a) * 半径, cy + math.sin(a) * 半径))
    return 点


def 拉伸(点: list[tuple[float, float]], 高: float) -> trimesh.Trimesh:
    n = len(点)
    顶点 = [(x, y, 0) for x, y in 点] + [(x, y, 高) for x, y in 点]
    面: list[tuple[int, int, int]] = []
    for i in range(n):
        j = (i + 1) % n
        面.append((i, j, n + j))
        面.append((i, n + j, n + i))
    for i in range(1, n - 1):
        面.append((0, i + 1, i))
        面.append((n, n + i, n + i + 1))
    return trimesh.Trimesh(vertices=np.array(顶点), faces=np.array(面), process=True)


def 圆角盒(宽: float, 高: float, 厚: float, 半径: float, z: float = 0) -> trimesh.Trimesh:
    网格 = 拉伸(圆角矩形点(宽, 高, 半径), 厚)
    网格.apply_translation([0, 0, z])
    return 网格


def 盒子(宽: float, 高: float, 厚: float, x: float, y: float, z: float) -> trimesh.Trimesh:
    网格 = trimesh.creation.box(extents=[宽, 高, 厚])
    网格.apply_translation([x, y, z + 厚 / 2])
    return 网格


def 圆柱(半径: float, 厚: float, x: float, y: float, z: float, 段数: int = 72) -> trimesh.Trimesh:
    网格 = trimesh.creation.cylinder(radius=半径, height=厚, sections=段数)
    网格.apply_translation([x, y, z + 厚 / 2])
    return 网格


def 合并导出(名称: str, meshes: list[trimesh.Trimesh]) -> None:
    输出目录.mkdir(parents=True, exist_ok=True)
    合并 = trimesh.util.concatenate(meshes)
    合并.update_faces(合并.unique_faces())
    合并.update_faces(合并.nondegenerate_faces())
    合并.remove_unreferenced_vertices()
    合并.export(输出目录 / 名称)


def 底壳() -> None:
    件: list[trimesh.Trimesh] = []

    # 底壳基体。不是布尔挖空版本，而是打印友好的托盘式装配骨架。
    件.append(圆角盒(76, 54, 3.0, 19))          # 底板
    # 周边加强筋/围墙。
    件.append(盒子(54, 2.2, 10, 0, 25, 3))
    件.append(盒子(54, 2.2, 10, 0, -25, 3))
    件.append(盒子(2.2, 34, 10, 36, 0, 3))
    件.append(盒子(2.2, 34, 10, -36, 0, 3))

    # 模块仓占位凸台，装配时用双面胶/泡棉固定。
    件.append(盒子(38, 28, 1.2, 0, 4, 3.2))       # ESP32-S3 小板区
    件.append(盒子(52, 34, 1.0, 0, -9, 3.2))      # 电池区
    件.append(盒子(18, 14, 1.2, -24, 16, 3.2))    # 麦克风区
    件.append(盒子(24, 18, 1.2, 24, 15, 3.2))     # 充电/存储区

    # M2 螺丝柱。中心小柱是钻孔定位点，不做穿孔，保证 STL 封闭。
    for x, y in [(-27, 17), (27, 17), (-27, -17), (27, -17)]:
        件.append(圆柱(3.4, 9, x, y, 3.0, 48))
        件.append(圆柱(0.7, 0.8, x, y, 12.0, 24))

    # 背面磁吸/夹子定位凸台。
    件.append(圆角盒(42, 10, 2.0, 4, 0))
    件[-1].apply_translation([0, -24, 0])

    合并导出("PebbleD1_A_V1_底壳_可装配.stl", 件)


def 面盖() -> None:
    件: list[trimesh.Trimesh] = []
    件.append(圆角盒(76, 54, 3.0, 19))

    # 面盖视觉层次。开口先用凸起/凹位表示，后续精修再做布尔孔。
    件.append(圆角盒(64, 42, 1.5, 16, 3.0))
    件.append(圆柱(15, 2.2, 0, -3, 4.4))         # 主交互区
    件.append(盒子(34, 3.2, 1.2, 0, 18, 4.8))     # 灯条窗

    # 麦克风声孔阵列，先做浅凸/定位，打印后可用钻头开孔。
    for x in [-10, -5, 0, 5, 10]:
        件.append(圆柱(1.0, 1.0, x, 23, 4.8, 24))

    # 侧边隐私拨键槽位置标记。
    件.append(盒子(4, 18, 1.2, 38, 0, 4.7))

    # 螺丝位浅标记。
    for x, y in [(-27, 17), (27, 17), (-27, -17), (27, -17)]:
        件.append(圆柱(1.7, 1.2, x, y, 4.8, 32))

    合并导出("PebbleD1_A_V1_面盖_可装配.stl", 件)


def 主交互键() -> None:
    件 = [
        圆柱(13.5, 3.6, 0, 0, 0, 72),
        圆柱(8.5, 1.2, 0, 0, 3.6, 72),
    ]
    合并导出("PebbleD1_A_V1_主交互键.stl", 件)


def 背夹() -> None:
    件 = [
        圆角盒(46, 16, 4, 5),
        圆角盒(42, 8, 8, 4, 3.5),
    ]
    件[-1].apply_translation([0, 0, 2])
    for x in [-16, 16]:
        件.append(圆柱(2.0, 1.2, x, 0, 7.8, 24))
    合并导出("PebbleD1_A_V1_背夹_磁吸占位.stl", 件)


def 装配预览() -> None:
    件 = [
        圆角盒(76, 54, 18, 19),
        圆角盒(64, 42, 2, 16, 18),
        圆柱(15, 3, 0, -3, 20),
        盒子(34, 3.2, 1.2, 0, 18, 21.5),
        盒子(4, 18, 1.2, 38, 0, 10),
    ]
    合并导出("PebbleD1_A_V1_装配预览.stl", 件)


def main() -> None:
    底壳()
    面盖()
    主交互键()
    背夹()
    装配预览()
    print(f"已生成可装配外壳 STL 到：{输出目录}")


if __name__ == "__main__":
    main()
