// SatFeedActor — 定時向 SatDashboard 軌道資料服務（Rust，預設 http://127.0.0.1:5013）取得衛星位置，
// 以 Cesium for Unreal 之 CesiumGeoreference 將經緯高轉為 Unreal 座標，畫在 Cesium 地球上。
// 與網頁版 CesiumJS 地球儀共用同一套 API：/api/positions、/api/position/{id}、/api/sat_orbit。
#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Interfaces/IHttpRequest.h"
#include "SatFeedActor.generated.h"

class UInstancedStaticMeshComponent;
class UMaterialInterface;
class ACesiumGeoreference;
class FJsonObject;

UCLASS()
class SATVIZ_API ASatFeedActor : public AActor
{
	GENERATED_BODY()

public:
	ASatFeedActor();

	/** SatDashboard 位址（本機執行時預設 5013 埠） */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	FString ServerUrl = TEXT("http://127.0.0.1:5013");

	/** 星系篩選：country／purpose／era／constellation（同 SatDashboard /api/positions） */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	FString FilterType = TEXT("constellation");

	/** 篩選值，例如 Starlink、OneWeb；留白則不顯示星系 */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	FString FilterValue = TEXT("Starlink");

	/** 排除碎片與火箭體 */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	bool bPayloadOnly = true;

	/** 個別追蹤之衛星（NORAD），以較大標記與軌道線顯示 */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	TArray<int32> TrackedNorad = {25544};

	/** 位置更新間隔（秒） */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed", meta = (ClampMin = "0.5"))
	float PollSeconds = 2.0f;

	/** 軌道線更新間隔（秒） */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed", meta = (ClampMin = "10"))
	float OrbitRefreshSeconds = 60.0f;

	/** 軌道線長度（小時）與取樣點數 */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed", meta = (ClampMin = "0.1", ClampMax = "24"))
	float OrbitHours = 1.6f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed", meta = (ClampMin = "16", ClampMax = "720"))
	int32 OrbitPoints = 180;

	/** 星系標記與追蹤標記直徑（公里）；由太空視角觀看時需放大才看得到 */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed", meta = (ClampMin = "0.1"))
	float MarkerSizeKm = 25.0f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed", meta = (ClampMin = "0.1"))
	float TrackedSizeKm = 80.0f;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	FColor OrbitColor = FColor(255, 196, 0);

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	TObjectPtr<UMaterialInterface> MarkerMaterial;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "SatFeed")
	TObjectPtr<UMaterialInterface> TrackedMaterial;

	/** 最近一次更新之衛星數（供 UI 顯示） */
	UPROPERTY(VisibleInstanceOnly, BlueprintReadOnly, Category = "SatFeed")
	int32 FleetCount = 0;

	/** 最近一次資料時間（SatDashboard 回傳之 timestamp） */
	UPROPERTY(VisibleInstanceOnly, BlueprintReadOnly, Category = "SatFeed")
	FString LastTimestamp;

	/** 立即重新取得位置與軌道（例如在 UI 更換星系後呼叫） */
	UFUNCTION(BlueprintCallable, Category = "SatFeed")
	void RefreshNow();

protected:
	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

	UPROPERTY(VisibleAnywhere, Category = "SatFeed")
	TObjectPtr<UInstancedStaticMeshComponent> FleetMarkers;

	UPROPERTY(VisibleAnywhere, Category = "SatFeed")
	TObjectPtr<UInstancedStaticMeshComponent> TrackedMarkers;

private:
	void Poll();
	void RefreshOrbits();
	void GetJson(const FString& Path, TFunction<void(const TSharedPtr<FJsonObject>&)> OnOk);
	void ApplyFleet(const TSharedPtr<FJsonObject>& Json);
	void ApplyTracked(int32 Slot, const TSharedPtr<FJsonObject>& Json);
	void DrawOrbit(const TSharedPtr<FJsonObject>& Json);
	bool ToUnreal(double Lon, double Lat, double AltKm, FVector& Out) const;
	void UpdateInstances(UInstancedStaticMeshComponent* Ism, const TArray<FTransform>& Xf);

	UPROPERTY(Transient)
	TObjectPtr<ACesiumGeoreference> Georef;

	FTimerHandle PollTimer;
	FTimerHandle OrbitTimer;
	bool bFleetInFlight = false;
	TArray<FTransform> TrackedXf;
	TArray<TArray<FVector>> OrbitPolylines;
};
