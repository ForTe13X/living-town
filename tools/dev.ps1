param(
    [ValidateSet('Verify','Pipeline','Sandbox','SandboxDemo','Market','MarketDemo','RoadTour','MetroTour','DowntownTour','Journey','StoreyDemo','WorkshopDemo','CellarDemo','CourtDemo','IndustryDemo','EstateDemo','TractDemo','TractPairDemo','UrbanBlockDemo','DenseBlockDemo','HousingMixDemo','HousingDistrictDemo','AttachedHomesDemo','AttachedJogDemo','CompactRowDemo','CompactRowJogDemo','StudioDemo','StudioHallDemo','StudioTransferDemo','MotelDemo','HotelDemo','HallHotelDemo','CivicDemo','FringeDemo','CompactDemo','FarmDemo','ShoreDemo','ApartmentDemo','ShopDemo','ShopFlatDemo','RetailStackDemo','SetbackDemo','TowerDemo','InfillDemo','HouseDemo','WalkupDemo','VerifyReference','Client','Oracle','Coverage','Build')][string]$Action='Sandbox',
    [string[]]$PipelineArgs=@(),
    [string]$ReferenceImage='',
    [UInt64]$Seed=573114,
    [string]$Kit='coastal',
    [string]$RecordVideo='',
    [ValidateSet(15,30)][int]$RecordFps=15,
    [switch]$FixedCapture,
    [switch]$HideHud,
    [int[]]$RowAt,
    [int[]]$TractAt,
    [int[]]$MotelAt,
    [int[]]$HotelAt,
    [string]$HotelCheckpoint,
    [ValidateSet('compact','dining')][string]$HallHotelKind='compact',
    [int[]]$HallHotelAt,
    [ValidateSet('exterior','business','rear','transverse','gallery','gallery-other','gallery-three','gallery-hall','gallery-living')][string]$ShopFlatKind='exterior',
    [int[]]$ShopFlatAt,
    [string]$ShopFlatCheckpoint,
    [switch]$Region,
    [switch]$Expedition,
    [ValidateSet('home','apartment','shop','grocery','neighborhood-shop','workshop','factory','textile-mill','wood-products','food-processing','metalworking','civic','hotel','motel','hospital','bank','cinema','outpost','park','meadow','woodland','wetland','orchard','fiber-field','woodlot')][string]$Visit,
    [switch]$Observe,
    [switch]$Resume,
    [ValidateSet('center-hall','side-hall-wing','rear-stair')][string]$HouseFamily='center-hall',
    [ValidateSet('garden','market')][string]$CourtKind='garden',
    [ValidateSet('warehouse','fabrication')][string]$IndustryKind='warehouse',
    [ValidateSet('library','evening')][string]$CivicKind='library',
    [ValidateSet('hall','vestibule')][string]$WalkupKind='vestibule',
    [ValidateSet('classic','front','side')][string]$ShopAccess='classic',
    [ValidateRange(1,6)][double]$JourneyRate=1,
    [ValidateNotNullOrEmpty()][string]$Adapter,
    [switch]$Release,
    [ValidateSet('balanced','high','path-traced')][string]$Quality,
    [ValidateRange(1,32)][int]$Workers=1,
    [switch]$PlanOnly
)
$ErrorActionPreference='Stop'
if(($Visit -or $Observe -or $Expedition) -and $Action -ne 'Sandbox'){throw '-Visit, -Observe and -Expedition are options of the Sandbox action.'}
if($Expedition -and $Region){throw 'Choose either -Expedition or -Region.'}
if($PSBoundParameters.ContainsKey('RecordFps') -and -not $RecordVideo){throw '-RecordFps requires -RecordVideo.'}
if($FixedCapture -and ((-not $Observe -and $Action -notin @('HallHotelDemo','ShopFlatDemo','MarketDemo')) -or -not $RecordVideo -or ($Resume -and -not $Observe) -or $HotelCheckpoint -or $ShopFlatCheckpoint)){
    throw '-FixedCapture requires a recorded observation, or a fresh recorded HallHotelDemo, ShopFlatDemo or MarketDemo.'
}
if($PSBoundParameters.ContainsKey('ShopFlatAt') -and ($Action -ne 'ShopFlatDemo' -or $ShopFlatAt.Count -ne 2)){
    throw '-ShopFlatAt takes two storefront entrance coordinates for ShopFlatDemo.'
}
if($ShopFlatCheckpoint -and ($Action -ne 'ShopFlatDemo' -or $PSBoundParameters.ContainsKey('ShopFlatAt'))){
    throw '-ShopFlatCheckpoint reads the storefront address from a saved ShopFlatDemo.'
}
if($PSBoundParameters.ContainsKey('TractAt') -and ($TractAt.Count -ne 2 -or $Action -ne 'TractDemo')){
    throw '-TractAt takes the two tract ID coordinates for TractDemo.'
}
if($PSBoundParameters.ContainsKey('RowAt') -and ($RowAt.Count -ne 2 -or $Action -notin @('CompactRowDemo','CompactRowJogDemo'))){
    throw '-RowAt takes the two coordinates of a front door for CompactRowDemo or CompactRowJogDemo.'
}
if($PSBoundParameters.ContainsKey('MotelAt') -and ($MotelAt.Count -ne 2 -or $Action -ne 'MotelDemo')){
    throw '-MotelAt takes the two coordinates of a reception entrance for MotelDemo.'
}
if($PSBoundParameters.ContainsKey('HotelAt') -and ($HotelAt.Count -ne 2 -or $Action -ne 'HotelDemo')){
    throw '-HotelAt takes the two coordinates of a lobby entrance for HotelDemo.'
}
if($PSBoundParameters.ContainsKey('HallHotelAt') -and ($HallHotelAt.Count -ne 2 -or $Action -ne 'HallHotelDemo')){
    throw '-HallHotelAt takes the two entrance coordinates for HallHotelDemo.'
}
if($HotelCheckpoint -and ($Action -notin @('HotelDemo','HallHotelDemo') -or $PSBoundParameters.ContainsKey('HotelAt') -or $PSBoundParameters.ContainsKey('HallHotelAt'))){
    throw '-HotelCheckpoint restores the address from a saved world. Use it with HotelDemo or HallHotelDemo.'
}
if($Action -in @('HousingDistrictDemo','AttachedHomesDemo','AttachedJogDemo','CompactRowDemo','CompactRowJogDemo','StudioDemo','StudioHallDemo','StudioTransferDemo','MotelDemo','HotelDemo','HallHotelDemo','ShopFlatDemo','Market','MarketDemo') -and -not $PSBoundParameters.ContainsKey('Seed')){$Seed=42}
$pzRoot=Split-Path -Parent $PSScriptRoot
# The launcher runs one foreground action at a time in this checkout.
# These are per-pool limits. GPU/driver threads and compiler internals are separate.
$pzLimits=[ordered]@{
    CARGO_BUILD_JOBS="$Workers"
    RUST_TEST_THREADS='1'
    RAYON_NUM_THREADS="$Workers"
    SURVIVAL_LAB_WORKERS="$Workers"
    OMP_NUM_THREADS='1'
    OPENBLAS_NUM_THREADS='1'
    MKL_NUM_THREADS='1'
}
$pzLocal=Join-Path $pzRoot 'local'
# Keep compiler scratch off the system disk when the checkout lives elsewhere.
# The process environment is restored by the existing finally block.
$pzScratch=if($env:SL_TMP_DIR){$env:SL_TMP_DIR}elseif($env:TEMP -like 'C:\*' -and $pzRoot -notlike 'C:\*'){Join-Path $pzLocal 'tmp'}
if($pzScratch){
    $pzLimits['TEMP']=$pzScratch
    $pzLimits['TMP']=$pzScratch
}
$pzLockPath=Join-Path $pzLocal 'dev-run.lock'
if($PlanOnly){
    [pscustomobject]@{
        Root=$pzRoot
        Action=$Action
        Lock=$pzLockPath
        Limits=[pscustomobject]$pzLimits
        WholeWorkspace=($Action -in @('Verify','Build'))
        StartsGame=($Action -notin @('Oracle','VerifyReference','Verify','Build','Coverage','Pipeline'))
        ExternalReference=($Action -in @('Oracle','VerifyReference','Coverage','Client'))
    }
    return
}
[void][IO.Directory]::CreateDirectory($pzLocal)
if($pzScratch){[void][IO.Directory]::CreateDirectory($pzScratch)}
try {
    $pzLease=[IO.File]::Open($pzLockPath,'OpenOrCreate','ReadWrite','None')
} catch [IO.IOException] {
    throw "Cannot obtain the developer run lock at $pzLockPath. Check for an active run or an unavailable directory. No work started."
}
$pzBefore=@{}
$pzPushed=$false
try{
    foreach($key in (@($pzLimits.Keys)+@('CARGO_HOME','RUSTUP_HOME','PATH','WGPU_ADAPTER_NAME','SURVIVAL_LAB_REFERENCE_IMAGE'))){
        $pzBefore[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
    }
    foreach($key in $pzLimits.Keys){
        [Environment]::SetEnvironmentVariable($key,$pzLimits[$key],'Process')
    }
    $pzCargoHome=Join-Path (Split-Path -Parent $pzRoot) '.toolchains\cargo'
    if(Test-Path -LiteralPath "$pzCargoHome\bin\cargo.exe"){
        $env:CARGO_HOME=$pzCargoHome
        $env:RUSTUP_HOME=Join-Path (Split-Path -Parent $pzRoot) '.toolchains\rustup'
        $env:PATH="$pzCargoHome\bin;$env:PATH"
    }
    $pzReleaseArgs=if($Release){@('--release')}else{@()}
    function Assert-Exit([string]$Step){if($LASTEXITCODE -ne 0){throw "$Step failed with exit code $LASTEXITCODE"}}
    Push-Location -LiteralPath $pzRoot
    $pzPushed=$true
    if($Adapter){$env:WGPU_ADAPTER_NAME=$Adapter}
    if($Action -in @('Oracle','VerifyReference')){
        py tools/reference_harness/generate_corpus.py
        Assert-Exit 'Java original-code oracle'
        py tools/lua_oracle/build_corpus.py
        Assert-Exit 'Original Kahlua/Lua oracle'
        py tools/reference_harness/generate_building_distance.py
        Assert-Exit 'Installed building distance and renderer oracle'
        py tools/reference_harness/generate_door_records.py
        Assert-Exit 'Installed door lock and binary save oracle'
        py tools/reference_harness/generate_stair_records.py
        Assert-Exit 'Installed stair and floor support oracle'
        py tools/reference_harness/generate_interior_records.py
        Assert-Exit 'Installed sound enclosure oracle'
        py tools/capture/generate_footstep_surfaces.py
        Assert-Exit 'Installed footstep surface oracle'
        $pzFootsteps=Get-Content -LiteralPath 'local/reference/footstep-vectors.jsonl' -Raw
        $pzInterior=Get-Content -LiteralPath 'local/reference/interior-vectors.jsonl' -Raw
        $pzStairs=Get-Content -LiteralPath 'local/reference/stair-vectors.jsonl' -Raw
        $pzJava=Get-Content -LiteralPath 'local\reference\oracle-vectors.jsonl' -Raw
        $pzLua=Get-Content -LiteralPath 'local\lua_oracle\lua-vectors.jsonl' -Raw
        $pzGeometry=Get-Content -LiteralPath 'local\reference\building-distance-vectors.jsonl' -Raw
        $pzDoors=Get-Content -LiteralPath 'local\reference\door-vectors.jsonl' -Raw
        $pzCombined=$pzJava.TrimEnd()+"`n"+$pzLua.TrimEnd()+"`n"+$pzGeometry.TrimEnd()+"`n"+$pzDoors.TrimEnd()+"`n"+$pzStairs.TrimEnd()+"`n"+$pzInterior.TrimEnd()+"`n"+$pzFootsteps.TrimEnd()+"`n"
        [IO.File]::WriteAllText((Join-Path $pzRoot 'local\reference\combined-vectors.jsonl'), $pzCombined, [Text.UTF8Encoding]::new($false))
    }
    if($Action -eq 'Coverage'){
        py tools/class_index/index_methods.py
        Assert-Exit 'Compiled instruction map'
        py tools/class_index/verify_javap.py
        Assert-Exit 'Independent disassembler cross-check'
    }
    if($Action -eq 'Verify'){
        cargo fmt --all --check
        Assert-Exit 'Formatting'
        cargo clippy --workspace --all-targets --locked -- -D warnings
        Assert-Exit 'Clippy'
        cargo test --workspace @pzReleaseArgs --locked
        Assert-Exit 'Workspace tests'
    }
    if($Action -eq 'Pipeline'){
        $pzPy=if(Get-Command python -ErrorAction SilentlyContinue){'python'}else{'py'}
        & $pzPy tools/sl_pipeline.py @PipelineArgs
        Assert-Exit 'Consolidated workflow pipeline'
    }
    if($Action -eq 'VerifyReference'){
        cargo run -p diff_runner --locked -- self-test local/reference/combined-vectors.jsonl --report local/reports/differential-debug.json
        Assert-Exit 'Debug differential and corruption detector'
        cargo run -p diff_runner --locked --release -- self-test local/reference/combined-vectors.jsonl --report local/reports/differential-release.json
        Assert-Exit 'Release differential and corruption detector'
    }
    if($Action -eq 'Build'){
        cargo build --workspace @pzReleaseArgs --locked
        Assert-Exit 'Build'
    }
    if($Action -eq 'Client'){
        if(-not $ReferenceImage){
            $pzCandidates=@(Get-ChildItem -LiteralPath 'local\reference\game-cache\Screenshots' -File -Filter '*.png' -Recurse -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending)
            if(-not $pzCandidates){throw 'Capture an original-game reference image first, or supply -ReferenceImage.'}
            $ReferenceImage=$pzCandidates[0].FullName
        }
        $env:SURVIVAL_LAB_REFERENCE_IMAGE=(Resolve-Path -LiteralPath $ReferenceImage).Path
        cargo run @pzReleaseArgs -p bevy_client --bin bevy_client --features compat-inspector --locked
        Assert-Exit 'Bevy inspector'
    }
    if($Action -in @('Sandbox','SandboxDemo','Market','MarketDemo','RoadTour','MetroTour','DowntownTour','Journey','StoreyDemo','WorkshopDemo','CellarDemo','CourtDemo','IndustryDemo','EstateDemo','TractDemo','TractPairDemo','UrbanBlockDemo','DenseBlockDemo','HousingMixDemo','HousingDistrictDemo','AttachedHomesDemo','AttachedJogDemo','CompactRowDemo','CompactRowJogDemo','StudioDemo','StudioHallDemo','StudioTransferDemo','MotelDemo','HotelDemo','HallHotelDemo','CivicDemo','FringeDemo','CompactDemo','FarmDemo','ShoreDemo','ApartmentDemo','ShopDemo','ShopFlatDemo','RetailStackDemo','SetbackDemo','TowerDemo','InfillDemo','HouseDemo','WalkupDemo')){
        $pzArgs=@('--seed',"$Seed",'--kit',$Kit)
        if($Visit){$pzArgs+=@('--visit',$Visit)}
        if($Expedition){$pzArgs+='--expedition'}
        $pzCapture='assembly'
        if($Region){
            $pzArgs+='--region'
            $pzCapture='region'
        }
        $pzKitTag=[IO.Path]::GetFileNameWithoutExtension($Kit) -replace '[^\p{L}\p{Nd}_-]','-'
        if($Observe){
            $pzPlace=if($Visit){$Visit}elseif($Expedition){'expedition'}else{'world'}
            $pzArgs+=@('--observe','--capture',"local/evidence/observe-$pzPlace-$Seed-$pzKitTag")
            if($Resume){$pzArgs+='--resume'}
        } elseif($Action -eq 'Market' -or $Action -eq 'MarketDemo'){
            $pzMarketFlag=if($Action -eq 'Market'){'--market'}else{'--market-demo'}
            $pzArgs+=@($pzMarketFlag,'--capture',"local/evidence/market-$Seed-$pzKitTag")
            if($Resume){$pzArgs+='--resume'}
        } elseif($Action -eq 'RoadTour'){
            $pzArgs+=@('--tour','--capture',"local/evidence/road-tour-$Seed-$pzKitTag")
        } elseif($Action -eq 'MetroTour'){
            $pzArgs+=@('--metro-tour','--capture',"local/evidence/metro-$Seed-$pzKitTag")
        } elseif($Action -eq 'DowntownTour'){
            $pzArgs+=@('--downtown-tour','--capture',"local/evidence/downtown-$Seed-$pzKitTag")
        } elseif($Action -eq 'Journey'){
            $pzRate=$JourneyRate.ToString([System.Globalization.CultureInfo]::InvariantCulture)
            $pzArgs+=@('--journey','--journey-rate',$pzRate,'--capture',"local/evidence/journey-$Seed-$pzKitTag-${pzRate}x")
        } elseif($Action -eq 'StoreyDemo'){
            $pzArgs+=@('--stairs-demo','--capture',"local/evidence/storeys-$Seed-$pzKitTag")
        } elseif($Action -eq 'WorkshopDemo'){
            $pzArgs+=@('--workshop-demo','--capture',"local/evidence/workshop-$Seed-$pzKitTag")
        } elseif($Action -eq 'CellarDemo'){
            $pzArgs+=@('--cellar-demo','--capture',"local/evidence/cellar-$Seed-$pzKitTag")
        } elseif($Action -eq 'CourtDemo'){
            $pzArgs+=@('--court-demo',$CourtKind,'--capture',"local/evidence/court-$CourtKind-$Seed-$pzKitTag")
        } elseif($Action -eq 'ShopFlatDemo'){
            if(-not $Region){$pzArgs+='--region'}
            $pzFlatDir="local/evidence/shop-flat-$ShopFlatKind-$Seed-$pzKitTag"
            $pzArgs+=@('--shop-flat-demo',$ShopFlatKind)
            if($PSBoundParameters.ContainsKey('ShopFlatAt')){
                $pzFlatDir+="-$($ShopFlatAt[0])-$($ShopFlatAt[1])"
                if(-not $Resume){$pzArgs+=@('--shop-flat-at',"$($ShopFlatAt[0])","$($ShopFlatAt[1])")}
            }
            $pzSave="$pzFlatDir/shop-flat-checkpoint.json"
            if($ShopFlatCheckpoint -or $Resume){
                if($ShopFlatCheckpoint){$pzSave=$ShopFlatCheckpoint}
                $pzSave=(Resolve-Path -LiteralPath $pzSave).Path
                $pzTag=(Get-FileHash -LiteralPath $pzSave -Algorithm SHA256).Hash.Substring(0,12).ToLowerInvariant()
                $pzFlatDir="local/evidence/shop-flat-return-$pzTag-$pzKitTag"
                $pzArgs+='--resume'
            }
            $pzArgs+=@('--capture',$pzFlatDir,'--save',$pzSave)
        } elseif($Action -eq 'HallHotelDemo'){
            if(-not $Region){$pzArgs+='--region'}
            $pzHallDir="local/evidence/hall-hotel-$HallHotelKind-$Seed-$pzKitTag"
            $pzArgs+=@('--hall-hotel-demo',$HallHotelKind)
            if($PSBoundParameters.ContainsKey('HallHotelAt')){
                $pzHallDir+="-$($HallHotelAt[0])-$($HallHotelAt[1])"
                $pzArgs+=@('--hall-hotel-at',"$($HallHotelAt[0])","$($HallHotelAt[1])")
            }
            $pzSave="$pzHallDir/hall-hotel-checkpoint.json"
            if($HotelCheckpoint -or $Resume){
                $pzDoorway=if($HotelCheckpoint){$HotelCheckpoint}else{"$pzHallDir/hall-hotel-doorway.json"}
                $pzSave=(Resolve-Path -LiteralPath $pzDoorway).Path
                $pzCheckpointTag=(Get-FileHash -LiteralPath $pzSave -Algorithm SHA256).Hash.Substring(0,12).ToLowerInvariant()
                $pzHallDir="local/evidence/hall-hotel-$HallHotelKind-return-$pzCheckpointTag-$pzKitTag"
                $pzArgs+='--resume'
            }
            $pzArgs+=@('--capture',$pzHallDir,'--save',$pzSave)
        } elseif($Action -eq 'CompactDemo'){
            $pzArgs+=@('--compact-demo','--capture',"local/evidence/compact-$Seed-$pzKitTag")
        } elseif($Action -eq 'FringeDemo'){
            $pzArgs+=@('--fringe-demo','--capture',"local/evidence/fringe-$Seed-$pzKitTag")
        } elseif($Action -eq 'CivicDemo'){
            $civicFlag=if($CivicKind -eq 'evening'){'--civic-evening'}else{'--civic-demo'}
            $pzArgs+=@($civicFlag,'--capture',"local/evidence/civic-$CivicKind-$Seed-$pzKitTag")
        } elseif($Action -in @('UrbanBlockDemo','DenseBlockDemo','HousingMixDemo','HousingDistrictDemo','AttachedHomesDemo','AttachedJogDemo','CompactRowDemo','CompactRowJogDemo','StudioDemo','StudioHallDemo','StudioTransferDemo','MotelDemo','HotelDemo')){
            if(-not $Region){$pzArgs+='--region'}
            $pzDistrict=switch($Action){
                'AttachedHomesDemo' {'attached-homes'}
                'AttachedJogDemo' {'attached-jog'}
                'CompactRowDemo' {'compact-row'}
                'CompactRowJogDemo' {'compact-row-jog'}
                'MotelDemo' {'motel'}
                'HotelDemo' {'hotel'}
                'StudioDemo' {'studio'}
                'StudioHallDemo' {'studio-hall'}
                'StudioTransferDemo' {'studio-transfer'}
                'HousingDistrictDemo' {'housing-district'}
                'HousingMixDemo' {'housing-mix'}
                'DenseBlockDemo' {'dense-block'}
                'UrbanBlockDemo' {'urban-block'}
            }
            $pzUrbanDir="local/evidence/$pzDistrict-$Seed-$pzKitTag"
            if($PSBoundParameters.ContainsKey('RowAt')){
                $pzUrbanDir+="-$($RowAt[0])-$($RowAt[1])"
                $pzArgs+=@('--row-at',"$($RowAt[0])","$($RowAt[1])")
            }
            if($PSBoundParameters.ContainsKey('MotelAt')){
                $pzUrbanDir+="-$($MotelAt[0])-$($MotelAt[1])"
                $pzArgs+=@('--motel-at',"$($MotelAt[0])","$($MotelAt[1])")
            }
            if($PSBoundParameters.ContainsKey('HotelAt')){
                $pzUrbanDir+="-$($HotelAt[0])-$($HotelAt[1])"
                $pzArgs+=@('--hotel-at',"$($HotelAt[0])","$($HotelAt[1])")
            }
            $pzSave="$pzUrbanDir/checkpoint.json"
            if($Action -eq 'HotelDemo' -and ($HotelCheckpoint -or $Resume)){
                if($HotelCheckpoint){$pzSave=(Resolve-Path -LiteralPath $HotelCheckpoint).Path}
                $pzCheckpointTag=(Get-FileHash -LiteralPath $pzSave -Algorithm SHA256).Hash.Substring(0,12).ToLowerInvariant()
                $pzUrbanDir="local/evidence/hotel-return-$pzCheckpointTag-$pzKitTag"
                $pzArgs+='--resume'
            }
            $pzArgs+=@("--$pzDistrict-demo",'--capture',$pzUrbanDir,'--save',$pzSave)
        } elseif($Action -eq 'TractPairDemo'){
            $pzArgs+=@('--tract-pair-demo','--capture',"local/evidence/tract-pair-$Seed-$pzKitTag")
        } elseif($Action -eq 'TractDemo'){
            $pzTractDir="local/evidence/tract-$Seed-$pzKitTag"
            if($PSBoundParameters.ContainsKey('TractAt')){
                $pzTractDir+="-$($TractAt[0])-$($TractAt[1])"
                $pzArgs+=@('--tract-at',"$($TractAt[0])","$($TractAt[1])")
            }
            $pzArgs+=@('--tract-demo','--capture',$pzTractDir)
        } elseif($Action -eq 'EstateDemo'){
            $pzArgs+=@('--estate-demo','--capture',"local/evidence/estate-$Seed-$pzKitTag")
        } elseif($Action -eq 'IndustryDemo'){
            $pzArgs+=@('--industry-demo',$IndustryKind,'--capture',"local/evidence/industry-$IndustryKind-$Seed-$pzKitTag")
        } elseif($Action -eq 'FarmDemo'){
            $pzArgs+=@('--rural-demo','farm','--capture',"local/evidence/farm-$Seed-$pzKitTag")
        } elseif($Action -eq 'ShoreDemo'){
            $pzArgs+=@('--rural-demo','shore','--capture',"local/evidence/shore-$Seed-$pzKitTag")
        } elseif($Action -eq 'ApartmentDemo'){
            $pzArgs+=@('--housing-demo','apartment','--capture',"local/evidence/housing-apartment-$Seed-$pzKitTag")
        } elseif($Action -eq 'ShopDemo'){
            $pzScene=if($ShopAccess -eq 'classic'){'shop'}else{"shop-$ShopAccess"}
            $pzArgs+=@('--housing-demo',$pzScene,'--capture',"local/evidence/housing-$pzScene-$Seed-$pzKitTag")
        } elseif($Action -eq 'RetailStackDemo'){
            $pzArgs+=@('--housing-demo','retail-stack','--capture',"local/evidence/retail-stack-$Seed-$pzKitTag")
        } elseif($Action -eq 'SetbackDemo'){
            $pzArgs+=@('--housing-demo','setback','--capture',"local/evidence/apartment-setback-$Seed-$pzKitTag")
        } elseif($Action -eq 'TowerDemo'){
            $pzArgs+=@('--housing-demo','tower','--capture',"local/evidence/tower-$Seed-$pzKitTag")
        } elseif($Action -eq 'InfillDemo'){
            $pzArgs+=@('--housing-demo','infill','--capture',"local/evidence/housing-infill-$Seed-$pzKitTag")
        } elseif($Action -eq 'HouseDemo'){
            $pzArgs+=@('--housing-demo',$HouseFamily,'--capture',"local/evidence/house-$HouseFamily-$Seed-$pzKitTag")
        } elseif($Action -eq 'WalkupDemo'){
            $pzArgs+=@('--housing-demo',"walkup-$WalkupKind",'--capture',"local/evidence/walkup-$WalkupKind-$Seed-$pzKitTag")
        } elseif($Action -eq 'SandboxDemo'){
            $pzArgs+=@('--demo','--capture',"local/evidence/$pzCapture-$Seed-$pzKitTag")
        } elseif($Resume){
            $pzArgs+='--resume'
        }
        if($RecordVideo){$pzArgs+=@('--record',$RecordVideo,'--record-fps',$RecordFps)}
        if($FixedCapture){$pzArgs+='--capture-fixed'}
        if($HideHud){$pzArgs+='--hide-hud'}
        if($Quality){$pzArgs+=@('--quality',$Quality)}
        $pzFeatureArgs=if($Action -notin @('Sandbox','Market')){@('--features','demos')}else{@()}
        cargo run @pzReleaseArgs @pzFeatureArgs -p bevy_client --bin sandbox --locked -- @pzArgs
        Assert-Exit 'Procedural sandbox'
    }
}finally{
    try {
        if($pzPushed){Pop-Location}
        foreach($key in $pzBefore.Keys){
            if($null -eq $pzBefore[$key]){
                [Environment]::SetEnvironmentVariable($key,[NullString]::Value,'Process')
            }else{
                [Environment]::SetEnvironmentVariable($key,$pzBefore[$key],'Process')
            }
        }
    }finally{
        $pzLease.Dispose()
    }
}
