# 生成 Cozmio Pebble D1 外观 STL。
# 用于拓竹快速打印体量、握持、佩戴和桌面放置测试。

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


def 导出(名称: str, meshes: list[trimesh.Trimesh]) -> None:
    输出目录.mkdir(parents=True, exist_ok=True)
    合并 = trimesh.util.concatenate(meshes)
    合并.update_faces(合并.unique_faces())
    合并.update_faces(合并.nondegenerate_faces())
    合并.remove_unreferenced_vertices()
    合并.export(输出目录 / 名称)


def 随身鹅卵石() -> None:
    # 主推：随身、磁吸、桌面三用。正面是主交互区和状态灯条。
    件 = [
        圆角盒(74, 52, 20, 20),
        圆角盒(62, 40, 2.0, 16, 19.4),       # 面盖柔和台阶
        圆柱(15, 3.0, 0, -3, 21.0),          # 主交互区
        盒子(34, 4, 1.2, 0, 18, 22.4),        # 状态灯条
        盒子(18, 3.0, 1.2, 0, 24, 22.4),      # 麦克风声孔装饰
        盒子(5, 18, 1.0, 37.8, 0, 10.0),      # 侧边隐私拨键位置
        圆角盒(30, 8, 1.8, 4, 20.5),         # 底部扩展触点区
    ]
    件[-1].apply_translation([0, -23, 0])
    for x in [-12, -7.2, -2.4, 2.4, 7.2, 12]:
        件.append(圆柱(1.2, 0.9, x, -24, 22.4, 24))
    导出("PebbleD1_A_随身鹅卵石_整机.stl", 件)


def 令牌款() -> None:
    # 更像“批准令牌”：确认感更强，适合突出 agent trust。
    件 = [
        圆角盒(66, 66, 19, 18),
        圆角盒(52, 52, 2.0, 14, 18.5),
        圆柱(18, 3.2, 0, -2, 20.2),
        圆柱(24, 1.0, 0, -2, 23.3),          # 灯环视觉
        盒子(32, 4, 1.2, 0, 23, 21.6),
        盒子(5, 17, 1.0, 33.8, 0, 9.5),
        圆角盒(28, 8, 1.8, 4, 19.7),
    ]
    件[-1].apply_translation([0, -29, 0])
    for x in [-10, -6, -2, 2, 6, 10]:
        件.append(圆柱(1.1, 0.9, x, -30, 21.6, 24))
    导出("PebbleD1_B_确认令牌_整机.stl", 件)


def 桌面底座款() -> None:
    # 更适合会议桌和展台：放桌上稳定，仍可拿起。
    件 = [
        圆角盒(82, 58, 21, 16),
        圆角盒(66, 42, 2.0, 13, 20.2),
        圆柱(16, 3.0, -18, -2, 21.8),
        圆角盒(34, 12, 2.8, 6, 21.8),
        盒子(36, 4, 1.2, 16, 19, 23.0),
        盒子(5, 18, 1.0, 41.8, 0, 10.2),
        圆角盒(32, 8, 1.8, 4, 21.0),
    ]
    件[3].apply_translation([16, -2, 0])
    件[-1].apply_translation([0, -26, 0])
    for x in [-12, -7.2, -2.4, 2.4, 7.2, 12]:
        件.append(圆柱(1.2, 0.9, x, -27, 22.8, 24))
    导出("PebbleD1_C_桌面底座感_整机.stl", 件)


def main() -> None:
    随身鹅卵石()
    令牌款()
    桌面底座款()
    print(f"已生成 STL 到：{输出目录}")


if __name__ == "__main__":
    main()

