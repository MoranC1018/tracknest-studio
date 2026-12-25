# Run after . .\dev.ps1 from the repository root. FFmpeg generates tones only.
$ErrorActionPreference='Stop'
$check=Join-Path $env:TEMP ("Tracknest-formats-"+[guid]::NewGuid())
New-Item -ItemType Directory -Path $check | Out-Null
$env:TRACKNEST_FORMATCHK=$check
try {
    foreach ($ext in 'wav','mp3','flac','ogg','aiff','m4a') {
        $file=Join-Path $check "Reference tone.$ext"
        ffmpeg -nostdin -hide_banner -loglevel error -f lavfi -i 'aevalsrc=0.4*sin(440*2*PI*t)|0.2*sin(660*2*PI*t):s=44100:d=1' -n "$file"
        if($LASTEXITCODE){throw "Cannot generate synthetic $ext"}
    }
    cargo test --locked --offline --manifest-path app/Cargo.toml --lib format_checks:: -- --ignored --nocapture
    if($LASTEXITCODE){throw "Format checks failed"}
}
finally {
    $env:TRACKNEST_FORMATCHK=$null
}
