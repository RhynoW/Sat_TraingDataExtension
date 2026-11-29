#include "SatFeedActor.h"

#include "CesiumGeoreference.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "DrawDebugHelpers.h"
#include "Dom/JsonObject.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "GenericPlatform/GenericPlatformHttp.h"
#include "HttpModule.h"
#include "Interfaces/IHttpResponse.h"
#include "Materials/MaterialInterface.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"
#include "TimerManager.h"
#include "UObject/ConstructorHelpers.h"

DEFINE_LOG_CATEGORY_STATIC(LogSatFeed, Log, All);

ASatFeedActor::ASatFeedActor()
{
	PrimaryActorTick.bCanEverTick = false;

	USceneComponent* Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);

	static ConstructorHelpers::FObjectFinder<UStaticMesh> Sphere(TEXT("/Engine/BasicShapes/Sphere.Sphere"));
	static ConstructorHelpers::FObjectFinder<UMaterialInterface> BasicMat(TEXT("/Engine/BasicShapes/BasicShapeMaterial.BasicShapeMaterial"));

	auto MakeIsm = [&](const TCHAR* Name) {
		UInstancedStaticMeshComponent* Ism = CreateDefaultSubobject<UInstancedStaticMeshComponent>(Name);
		Ism->SetupAttachment(Root);
		Ism->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		Ism->SetCastShadow(false);
		Ism->SetMobility(EComponentMobility::Movable);
		if (Sphere.Succeeded())
		{
			Ism->SetStaticMesh(Sphere.Object);
		}
		return Ism;
	};
	FleetMarkers = MakeIsm(TEXT("FleetMarkers"));
	TrackedMarkers = MakeIsm(TEXT("TrackedMarkers"));
	if (BasicMat.Succeeded())
	{
		MarkerMaterial = BasicMat.Object;
		TrackedMaterial = BasicMat.Object;
	}
}

void ASatFeedActor::BeginPlay()
{
	Super::BeginPlay();
	Georef = ACesiumGeoreference::GetDefaultGeoreference(this);
	if (!Georef)
	{
		UE_LOG(LogSatFeed, Error, TEXT("找不到 CesiumGeoreference；請先以 Cesium 面板加入 Cesium World Terrain。"));
		return;
	}
	if (MarkerMaterial)
	{
		FleetMarkers->SetMaterial(0, MarkerMaterial);
	}
	if (TrackedMaterial)
	{
		TrackedMarkers->SetMaterial(0, TrackedMaterial);
	}
	GetWorldTimerManager().SetTimer(PollTimer, this, &ASatFeedActor::Poll, PollSeconds, true, 0.1f);
	GetWorldTimerManager().SetTimer(OrbitTimer, this, &ASatFeedActor::RefreshOrbits, OrbitRefreshSeconds, true, 0.5f);
}

void ASatFeedActor::EndPlay(const EEndPlayReason::Type Reason)
{
	GetWorldTimerManager().ClearTimer(PollTimer);
	GetWorldTimerManager().ClearTimer(OrbitTimer);
	FlushPersistentDebugLines(GetWorld());
	Super::EndPlay(Reason);
}

void ASatFeedActor::RefreshNow()
{
	Poll();
	RefreshOrbits();
}

void ASatFeedActor::GetJson(const FString& Path, TFunction<void(const TSharedPtr<FJsonObject>&)> OnOk)
{
	TSharedRef<IHttpRequest, ESPMode::ThreadSafe> Req = FHttpModule::Get().CreateRequest();
	Req->SetURL(ServerUrl + Path);
	Req->SetVerb(TEXT("GET"));
	Req->SetTimeout(15.0f);
	TWeakObjectPtr<ASatFeedActor> Weak(this);
	Req->OnProcessRequestComplete().BindLambda(
		[Weak, OnOk = MoveTemp(OnOk), Path](FHttpRequestPtr, FHttpResponsePtr Resp, bool bOk) {
			if (!Weak.IsValid())
			{
				return;
			}
			if (!bOk || !Resp.IsValid() || Resp->GetResponseCode() != 200)
			{
				UE_LOG(LogSatFeed, Warning, TEXT("請求失敗 %s（HTTP %d）"), *Path, Resp.IsValid() ? Resp->GetResponseCode() : 0);
				OnOk(nullptr);
				return;
			}
			TSharedPtr<FJsonObject> Json;
			const TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(Resp->GetContentAsString());
			if (!FJsonSerializer::Deserialize(Reader, Json) || !Json.IsValid())
			{
				UE_LOG(LogSatFeed, Warning, TEXT("JSON 解析失敗 %s"), *Path);
				OnOk(nullptr);
				return;
			}
			OnOk(Json);
		});
	Req->ProcessRequest();
}

bool ASatFeedActor::ToUnreal(double Lon, double Lat, double AltKm, FVector& Out) const
{
	if (!Georef)
	{
		return false;
	}
	Out = Georef->TransformLongitudeLatitudeHeightPositionToUnreal(FVector(Lon, Lat, AltKm * 1000.0));
	return true;
}

void ASatFeedActor::UpdateInstances(UInstancedStaticMeshComponent* Ism, const TArray<FTransform>& Xf)
{
	if (Ism->GetInstanceCount() == Xf.Num())
	{
		Ism->BatchUpdateInstancesTransforms(0, Xf, /*bWorldSpace=*/true, /*bMarkRenderStateDirty=*/true, /*bTeleport=*/true);
	}
	else
	{
		Ism->ClearInstances();
		Ism->AddInstances(Xf, /*bShouldReturnIndices=*/false, /*bWorldSpace=*/true);
	}
}

void ASatFeedActor::Poll()
{
	// 星系（一次請求取得全部衛星）
	if (!FilterValue.IsEmpty() && !bFleetInFlight)
	{
		bFleetInFlight = true;
		const FString Path = FString::Printf(TEXT("/api/positions?ftype=%s&fval=%s&payload_only=%d"),
			*FGenericPlatformHttp::UrlEncode(FilterType), *FGenericPlatformHttp::UrlEncode(FilterValue), bPayloadOnly ? 1 : 0);
		GetJson(Path, [this](const TSharedPtr<FJsonObject>& Json) {
			bFleetInFlight = false;
			if (Json)
			{
				ApplyFleet(Json);
			}
		});
	}
	else if (FilterValue.IsEmpty() && FleetMarkers->GetInstanceCount() > 0)
	{
		FleetMarkers->ClearInstances();
		FleetCount = 0;
	}

	// 個別追蹤衛星
	TrackedXf.SetNum(TrackedNorad.Num());
	for (int32 i = 0; i < TrackedNorad.Num(); ++i)
	{
		GetJson(FString::Printf(TEXT("/api/position/%d"), TrackedNorad[i]), [this, i](const TSharedPtr<FJsonObject>& Json) {
			if (Json)
			{
				ApplyTracked(i, Json);
			}
		});
	}
}

void ASatFeedActor::ApplyFleet(const TSharedPtr<FJsonObject>& Json)
{
	const TArray<TSharedPtr<FJsonValue>>* Sats = nullptr;
	if (!Json->TryGetArrayField(TEXT("satellites"), Sats))
	{
		return;
	}
	const FVector Scale(MarkerSizeKm * 1000.0); // Engine Sphere 直徑 100 cm → 縮放 = 公里 × 1000
	TArray<FTransform> Xf;
	Xf.Reserve(Sats->Num());
	for (const TSharedPtr<FJsonValue>& V : *Sats)
	{
		const TSharedPtr<FJsonObject>* O = nullptr;
		if (!V->TryGetObject(O))
		{
			continue;
		}
		FVector P;
		if (ToUnreal((*O)->GetNumberField(TEXT("lon")), (*O)->GetNumberField(TEXT("lat")), (*O)->GetNumberField(TEXT("alt_km")), P))
		{
			Xf.Emplace(FQuat::Identity, P, Scale);
		}
	}
	UpdateInstances(FleetMarkers, Xf);
	FleetCount = Xf.Num();
	Json->TryGetStringField(TEXT("timestamp"), LastTimestamp);
}

void ASatFeedActor::ApplyTracked(int32 Slot, const TSharedPtr<FJsonObject>& Json)
{
	if (!TrackedXf.IsValidIndex(Slot))
	{
		return;
	}
	FVector P;
	if (ToUnreal(Json->GetNumberField(TEXT("lon")), Json->GetNumberField(TEXT("lat")), Json->GetNumberField(TEXT("alt_km")), P))
	{
		TrackedXf[Slot] = FTransform(FQuat::Identity, P, FVector(TrackedSizeKm * 1000.0));
		UpdateInstances(TrackedMarkers, TrackedXf);
	}
}

void ASatFeedActor::RefreshOrbits()
{
	OrbitPolylines.Reset();
	FlushPersistentDebugLines(GetWorld());
	for (const int32 Id : TrackedNorad)
	{
		GetJson(FString::Printf(TEXT("/api/sat_orbit?norad_id=%d&hours=%.2f&pts=%d"), Id, OrbitHours, OrbitPoints),
			[this](const TSharedPtr<FJsonObject>& Json) {
				if (Json)
				{
					DrawOrbit(Json);
				}
			});
	}
}

void ASatFeedActor::DrawOrbit(const TSharedPtr<FJsonObject>& Json)
{
	const TArray<TSharedPtr<FJsonValue>>* Pts = nullptr;
	if (!Json->TryGetArrayField(TEXT("positions"), Pts))
	{
		return;
	}
	TArray<FVector>& Line = OrbitPolylines.AddDefaulted_GetRef();
	for (const TSharedPtr<FJsonValue>& V : *Pts)
	{
		const TSharedPtr<FJsonObject>* O = nullptr;
		FVector P;
		if (V->TryGetObject(O) && ToUnreal((*O)->GetNumberField(TEXT("lon")), (*O)->GetNumberField(TEXT("lat")), (*O)->GetNumberField(TEXT("alt_km")), P))
		{
			Line.Add(P);
		}
	}
	// 持續型除錯線：Development 版與編輯器內 PIE／Standalone 可見（Shipping 版不繪製）
	for (int32 i = 1; i < Line.Num(); ++i)
	{
		DrawDebugLine(GetWorld(), Line[i - 1], Line[i], OrbitColor, /*bPersistentLines=*/true, -1.0f, 0, 3000.0f);
	}
}
