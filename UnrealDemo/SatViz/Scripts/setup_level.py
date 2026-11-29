"""在目前關卡加入 SatFeedActor，並把 Cesium 原點與觀察視角設在台灣上空。

用法（Unreal 編輯器內）：Tools → Execute Python Script… 選本檔；或在 Output Log 的 Cmd 列輸入
    py "<專案路徑>/Scripts/setup_level.py"
前提：已用 Cesium 面板「Quick Add」加入 Cesium World Terrain（含 Bing 影像）、Cesium SunSky 與 Dynamic Pawn。
"""
import unreal

ORIGIN = (121.0, 23.7, 0.0)          # 經度、緯度、高度（m）：台灣
VIEW_ALT_M = 12_000_000.0            # 觀察高度 12,000 km，可同時看到低軌星系與地球全貌

actors = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
level_actors = actors.get_all_level_actors()


def find(cls_name):
    return [a for a in level_actors if cls_name in a.get_class().get_name()]


georefs = find("CesiumGeoreference")
if not georefs:
    raise RuntimeError("找不到 CesiumGeoreference：請先在 Cesium 面板 Quick Add 加入 Cesium World Terrain。")
georef = georefs[0]
georef.set_editor_property("origin_longitude", ORIGIN[0])
georef.set_editor_property("origin_latitude", ORIGIN[1])
georef.set_editor_property("origin_height", ORIGIN[2])
unreal.log(f"Cesium 原點設為 {ORIGIN}")

if not find("SatFeedActor"):
    feed = actors.spawn_actor_from_class(unreal.SatFeedActor, unreal.Vector(0, 0, 0))
    feed.set_actor_label("SatFeed_Starlink")
    unreal.log("已加入 SatFeedActor（預設：Starlink 星系＋ISS 軌道線）")
else:
    unreal.log("SatFeedActor 已存在，略過")

pawns = find("DynamicPawn")
if pawns:
    pos = georef.transform_longitude_latitude_height_position_to_unreal(unreal.Vector(ORIGIN[0], ORIGIN[1], VIEW_ALT_M))
    pawns[0].set_actor_location(pos, False, True)
    pawns[0].set_actor_rotation(unreal.Rotator(roll=0.0, pitch=-90.0, yaw=0.0), True)
    unreal.log("Dynamic Pawn 移到台灣上空 12,000 km、朝下")
else:
    unreal.log_warning("找不到 Dynamic Pawn：請在 Cesium 面板 Quick Add 加入，否則 Play 時無法飛行操作")

unreal.get_editor_subsystem(unreal.LevelEditorSubsystem).save_current_level()
unreal.log("關卡已儲存")
