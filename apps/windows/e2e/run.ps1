# The Windows app, end to end, on a real Windows: install it the way a person
# would, open it on a daemon of its own, let it run its scripted check, and
# photograph the screen. Used by CI; runs the same on any Windows machine.
#
#   pwsh apps/windows/e2e/run.ps1 [-Installer <setup.exe>] [-Out <dir>] [-NucleoReal]
#
# The AI layer is checked too (docs/ia.md), with the installed core on a
# made-up home against made-up services: the usage footer, the order, a tab's
# AI menu, a switch to an account without a login of its own (the core opens
# its login) and to one that does not exist (refused), a login, and a close
# that sends a worktree to the Recycle Bin — this run's worktree, which no
# conversation made, is added to the core's answer by a stand-in in front of
# it (e2e/ia-falso.mjs); -NucleoReal leaves the stand-in out. Each moment
# worth seeing is photographed when the app asks (telas/<name>.png).
#
# So is the bar under Claude Code and Codex, against stand-ins of both
# (e2e/barra-falsa.mjs): the status line the app sets up in Claude Code's
# settings on opening, which the installer's keep-statusline.ps1 answers by
# saving the stand-in's JSON under the tab's shell — checked here from
# outside: the shell's parent is keepd, and the settings file kept all it
# had —, the bar showing both programs' model and effort, and each pick
# walking the program's own picker by keys.
#
# Exit 0 only when the app reported every step done.
param(
    [string]$Installer = "",
    [string]$Out = "",
    [int]$TimeoutSeconds = 300,
    [switch]$NucleoReal
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
if (-not $Out) { $Out = Join-Path $here 'out' }
New-Item -ItemType Directory -Force $Out | Out-Null

if (-not $Installer) {
    $Installer = Get-ChildItem (Join-Path $here '..\src-tauri\target\release\bundle\nsis') -Filter '*.exe' |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $Installer) { throw 'instalador não encontrado' }
Write-Host "==> instalando $Installer"
$p = Start-Process -FilePath $Installer -ArgumentList '/S' -PassThru -Wait
if ($p.ExitCode -ne 0) { throw "o instalador saiu com $($p.ExitCode)" }

$candidates = @(
    (Join-Path $env:LOCALAPPDATA 'Keep\Keep.exe'),
    (Join-Path $env:LOCALAPPDATA 'Programs\Keep\Keep.exe')
)
$app = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $app) {
    $app = Get-ChildItem $env:LOCALAPPDATA -Recurse -Filter 'Keep.exe' -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $app) { throw 'Keep.exe não foi instalado' }
$dir = Split-Path $app
Write-Host "==> instalado em $dir"
Get-ChildItem -Recurse $dir | Select-Object FullName, Length | Format-Table -AutoSize | Out-String | Write-Host

# A daemon, a state and a report of this run's own: nothing a person has open
# is touched, and nothing left from another run is read.
$env:KEEP_SOCKET = "keep-e2e-$PID"
$env:KEEP_STATE_DIR = Join-Path $Out 'state'
$env:KEEP_E2E_REPORT = Join-Path $Out 'report.json'
Remove-Item -Force -ErrorAction SilentlyContinue $env:KEEP_E2E_REPORT

# The AI layer on a made-up home: two Claude logins (the global one and a
# login folder of the Keep's) and a GPT one, whose owners and usage a
# made-up service on 127.0.0.1 answers. The core reads only this home and
# asks only that service (KEEP_IA_*), so no account of anybody's is touched.
$falso = Join-Path $here 'ia-falso.mjs'
$env:KEEP_IA_HOME = Join-Path $Out 'casa-ia'
$env:KEEP_IA_ESTADO = Join-Path $Out 'estado-ia'
New-Item -ItemType Directory -Force $env:KEEP_IA_ESTADO | Out-Null
Set-Content -Path (Join-Path $env:KEEP_IA_ESTADO 'skill-keep-desligada') -Value 'desligada na versão anterior'
$env:KEEP_IA_TESTE_CHAVEIRO = Join-Path $Out 'chaveiro-ia'
New-Item -ItemType Directory -Force $env:KEEP_IA_TESTE_CHAVEIRO | Out-Null
Set-Content -Path (Join-Path $env:KEEP_IA_TESTE_CHAVEIRO 'openrouter-api-key') -Value 'fixture'
Remove-Item Env:OPENROUTER_API_KEY -ErrorAction SilentlyContinue
& node $falso casa $env:KEEP_IA_HOME
if ($LASTEXITCODE -ne 0) { throw 'não consegui montar a casa falsa' }
$portFile = Join-Path $Out 'porta-ia.txt'
Remove-Item -Force -ErrorAction SilentlyContinue $portFile
$servico = Start-Process -FilePath node -ArgumentList @("`"$falso`"", 'servidor', "`"$portFile`"") -PassThru -WindowStyle Hidden
$until = (Get-Date).AddSeconds(15)
while (-not (Test-Path $portFile) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 200 }
if (-not (Test-Path $portFile)) { throw 'o serviço falso não abriu' }
$porta = (Get-Content $portFile -Raw).Trim()
$env:KEEP_IA_PERFIL_URL = "http://127.0.0.1:$porta/profile"
$env:KEEP_IA_CLAUDE_URL = "http://127.0.0.1:$porta/claude"
$env:KEEP_IA_CODEX_URL = "http://127.0.0.1:$porta/codex"
$env:KEEP_IA_OPENROUTER_URL = "http://127.0.0.1:$porta/openrouter"
$env:KEEP_IA_PTAX_URL = "http://127.0.0.1:$porta/ptax"
$env:KEEP_IA_GERENTE_EXTERNO = '0'
Write-Host "==> serviço falso de IA em 127.0.0.1:$porta"

# A worktree for the close question to send to the Recycle Bin — on the
# system drive, whose Bin is there for certain.
$base = Join-Path $env:TEMP "keep-e2e-ia-$PID"
$repo = Join-Path $base 'repo-ia'
$worktree = Join-Path $base 'wt-ia'
& git init -q $repo
& git -C $repo -c user.name=e2e -c user.email=e2e@keep.local commit -q --allow-empty -m inicio
& git -C $repo worktree add -q -b e2e-wt $worktree
Set-Content -Path (Join-Path $worktree 'nota.txt') -Value 'e2e'
if (-not (Test-Path (Join-Path $worktree '.git'))) { throw 'não consegui criar a worktree de teste' }

if ($NucleoReal) {
    $env:KEEP_E2E_IA = 'real'
} else {
    # The installed keep.exe answers; the stand-in only adds this run's
    # worktree, and answers what an older core would not know.
    $env:KEEP_E2E_IA = 'falso'
    $env:KEEP_IA_BIN = Join-Path $here 'keep-falso.cmd'
    $env:KEEP_E2E_REAL_KEEP = Join-Path $dir 'bin\keep.exe'
    $env:KEEP_E2E_FAKE_STATE = Join-Path $Out 'ia-falso.json'
    @{ caminhoWorktree = $worktree } | ConvertTo-Json | Set-Content -Path $env:KEEP_E2E_FAKE_STATE
}

# Stand-ins for the programs whose busy mark the roteiro photographs: a
# claude.cmd and a codex.cmd that print a line and stay in front of the
# shell, as the real ones do. Reached by KEEP_E2E_FALSOS, not by PATH: the AI core looks for claude and codex on PATH.
$falsos = Join-Path $Out 'falsos'
New-Item -ItemType Directory -Force $falsos | Out-Null
foreach ($nome in @('claude', 'codex')) {
    Set-Content -Path (Join-Path $falsos "$nome.cmd") -Value "@echo off`r`necho $nome (e2e)`r`nping -n 300 127.0.0.1 >nul"
}
$env:KEEP_E2E_FALSOS = $falsos

# The bar: Claude Code's settings in a folder of this run's
# (CLAUDE_CONFIG_DIR, which Claude Code and the app both read), with
# something in it the status line must leave as it was; the status files in
# another; Codex's model cache as Codex 0.162.1 keeps it; and the stand-ins
# behind a claude.cmd and a codex.cmd, so the daemon names them as it names
# the real ones.
$utf8 = New-Object System.Text.UTF8Encoding($false)
$env:CLAUDE_CONFIG_DIR = Join-Path $Out 'claude'
$env:KEEP_STATUS_DIR = Join-Path $Out 'status'
$env:CODEX_HOME = Join-Path $Out 'codex'
$barra = Join-Path $Out 'barra'
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $env:CLAUDE_CONFIG_DIR, $env:KEEP_STATUS_DIR, $env:CODEX_HOME, $barra
foreach ($pasta in @($env:CLAUDE_CONFIG_DIR, $env:CODEX_HOME, $barra)) { New-Item -ItemType Directory -Force $pasta | Out-Null }
$settingsAntes = "{`n  `"theme`": `"dark`",`n  `"model`": `"claude-fable-5-1`",`n  `"permissions`": {`n    `"allow`": [`n      `"Bash(git status)`"`n    ]`n  }`n}`n"
[System.IO.File]::WriteAllText((Join-Path $env:CLAUDE_CONFIG_DIR 'settings.json'), $settingsAntes, $utf8)
$niveis = '[{"effort": "low"}, {"effort": "medium"}, {"effort": "high"}, {"effort": "xhigh"}'
$cache = @"
{"fetched_at": "2026-10-12T23:46:00Z", "client_version": "0.162.1", "models": [
 {"slug": "gpt-6.1-sol", "display_name": "GPT-6.1-Sol", "visibility": "list", "priority": 1,
  "default_reasoning_level": "low", "supported_reasoning_levels": $niveis]},
 {"slug": "gpt-6-astra", "display_name": "GPT-6-Astra", "visibility": "list", "priority": 2,
  "default_reasoning_level": "medium", "supported_reasoning_levels": $niveis, {"effort": "max"}, {"effort": "ultra"}]},
 {"slug": "gpt-reserve", "display_name": "GPT-Reserve", "visibility": "hide", "priority": 2,
  "default_reasoning_level": "medium", "supported_reasoning_levels": $niveis]},
 {"slug": "gpt-6-sol", "display_name": "GPT-6-Sol", "visibility": "list", "priority": 3,
  "default_reasoning_level": "medium", "supported_reasoning_levels": $niveis, {"effort": "max"}, {"effort": "ultra"}]}
]}
"@
[System.IO.File]::WriteAllText((Join-Path $env:CODEX_HOME 'models_cache.json'), $cache, $utf8)
$barraFalsa = Join-Path $here 'barra-falsa.mjs'
foreach ($nome in @('claude', 'codex')) {
    Set-Content -Path (Join-Path $barra "$nome.cmd") -Value "@echo off`r`nnode `"$barraFalsa`" $nome"
}
$env:KEEP_E2E_BARRA = $barra
$env:KEEP_STATUSLINE_TRACE = Join-Path $barra 'statusline-trace.txt'

# A program asking for the Kitty keyboard protocol, for the roteiro to type
# into a shell and see what the PTY lets through each way (sonda-teclado.mjs).
$env:KEEP_E2E_SONDA = Join-Path $here 'sonda-teclado.mjs'

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Save-Screen([string]$path) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

# The photographs the app asks for, mid-run: <name>.pedido in, <name>.png out.
$telas = Join-Path $Out 'telas'
function Serve-Shots {
    if (-not (Test-Path $telas)) { return }
    Get-ChildItem $telas -Filter '*.pedido' -ErrorAction SilentlyContinue | ForEach-Object {
        Start-Sleep -Milliseconds 250
        Save-Screen (Join-Path $telas ($_.BaseName + '.png'))
        Remove-Item -Force -ErrorAction SilentlyContinue $_.FullName
        Write-Host "    tela $($_.BaseName)"
    }
}

Write-Host '==> abrindo o Keep'
$keep = Start-Process -FilePath $app -PassThru
$deadline = (Get-Date).AddSeconds($TimeoutSeconds)
while (-not (Test-Path $env:KEEP_E2E_REPORT) -and (Get-Date) -lt $deadline) {
    Serve-Shots
    Start-Sleep -Milliseconds 200
}
Start-Sleep -Seconds 2
Save-Screen (Join-Path $Out 'tela.png')

# The bar, from outside the app, while its tabs still run: the status file is
# named after the tab's shell — whose parent is keepd — and holds what the
# Claude Code stand-in said; the settings file took the status line pointing
# at the script the installer put beside the app, and kept every byte it had.
$barraProblemas = @()
$barraLinhas = @()
if (Test-Path $env:KEEP_E2E_REPORT) {
    $relatorio = Get-Content $env:KEEP_E2E_REPORT -Raw | ConvertFrom-Json
    $shellPid = [int]$relatorio.barra.shellPid
    if ($shellPid -le 0) {
        $barraProblemas += 'o roteiro não disse o shell da aba do Claude falso'
    } else {
        $shellProc = Get-CimInstance Win32_Process -Filter "ProcessId = $shellPid"
        $paiProc = if ($shellProc) { Get-CimInstance Win32_Process -Filter "ProcessId = $($shellProc.ParentProcessId)" } else { $null }
        $arquivo = Join-Path $env:KEEP_STATUS_DIR "$shellPid.json"
        $conteudo = if (Test-Path $arquivo) { Get-Content $arquivo -Raw } else { '' }
        $barraLinhas += "shell da aba: $shellPid ($($shellProc.Name)); pai: $($paiProc.ProcessId) ($($paiProc.Name)); $($arquivo): $conteudo"
        if (-not $shellProc -or -not $paiProc -or $paiProc.Name -notlike 'keepd*') {
            $barraProblemas += "o pai do shell $shellPid não é o keepd: $($paiProc.Name)"
        }
        if ($conteudo -notmatch 'keep-e2e-claude') { $barraProblemas += "o $shellPid.json não tem o JSON do Claude falso" }
    }
    $script = Join-Path $dir 'keep-statusline.ps1'
    $esperado = 'powershell -NoProfile -ExecutionPolicy Bypass -File "' + ($script -replace '\\', '/') + '"'
    $settingsDepois = [string]$relatorio.barra.settings
    $barraLinhas += "settings.json ao abrir: $settingsDepois"
    if (-not (Test-Path $script)) { $barraProblemas += "o instalador não pôs o keep-statusline.ps1 em $dir" }
    $comando = try { ($settingsDepois | ConvertFrom-Json).statusLine.command } catch { $null }
    if ($comando -ne $esperado) { $barraProblemas += "statusLine: $comando; esperada: $esperado" }
    $prefixo = $settingsAntes.Substring(0, $settingsAntes.LastIndexOf('}')).TrimEnd()
    if (-not $settingsDepois.StartsWith($prefixo)) { $barraProblemas += 'o settings.json mudou além da statusLine' }
} else {
    $barraProblemas += 'sem relatório'
}
foreach ($log in @('claude-statusline.txt', 'statusline-trace.txt', 'claude-teclas.txt', 'codex-teclas.txt')) {
    $caminho = Join-Path $barra $log
    if (Test-Path $caminho) { $barraLinhas += "--- $($log):"; $barraLinhas += (Get-Content $caminho) }
}
$appLog = Join-Path $env:KEEP_STATE_DIR 'app.log'
if (Test-Path $appLog) { $barraLinhas += '--- app.log:'; $barraLinhas += (Get-Content $appLog) }
$barraResumo = if ($barraProblemas.Count -eq 0) { 'ok' } else { 'FALHOU: ' + ($barraProblemas -join '; ') }
Set-Content -Path (Join-Path $Out 'barra.txt') -Value (@("barra: $barraResumo") + $barraLinhas)
Write-Host "==> barra: $barraResumo"
$barraLinhas | ForEach-Object { Write-Host "    $_" }

# The worktree the close sent away: gone from its place, and in the Recycle
# Bin — the stand-in wrote down where the app said it went.
$lixeira = 'sem conferência'
if (-not $NucleoReal) {
    $estado = Get-Content $env:KEEP_E2E_FAKE_STATE -Raw | ConvertFrom-Json
    $destino = $estado.concluido.destino
    $saiu = -not (Test-Path $worktree)
    $naLixeira = $destino -and ($destino -match '\$Recycle\.Bin\\[^\\]+\\\$R') -and (Test-Path -LiteralPath $destino)
    $lixeira = "saiu do lugar: $saiu; destino: $destino; está na Lixeira: $naLixeira"
    if (-not ($saiu -and $naLixeira)) { $lixeira = "FALHOU: $lixeira" }
    Write-Host "==> worktree: $lixeira"
    Copy-Item -ErrorAction SilentlyContinue "$($env:KEEP_E2E_FAKE_STATE).chamadas.log" (Join-Path $Out 'ia-chamadas.txt')
}
Set-Content -Path (Join-Path $Out 'lixeira.txt') -Value $lixeira
if ($servico) { Stop-Process -Id $servico.Id -Force -ErrorAction SilentlyContinue }

$cli = Join-Path $dir 'bin\keep.exe'
if (Test-Path $cli) {
    & $cli ls 2>&1 | Tee-Object -FilePath (Join-Path $Out 'keep-ls.txt') | Write-Host
}
# The tabs that died within seconds of opening, before anyone saw them: how each ended, as the daemon wrote it down.
$abas = Join-Path $env:LOCALAPPDATA 'Keep\abas.log'
if (Test-Path $abas) {
    Copy-Item $abas (Join-Path $Out 'abas.txt')
    Write-Host '==> abas que morreram ao abrir:'
    Get-Content $abas | ForEach-Object { Write-Host "    $_" }
}
Get-Process | Where-Object { $_.ProcessName -in @('Keep', 'keepd', 'OpenConsole', 'conhost', 'pwsh', 'powershell') } |
    Select-Object ProcessName, Id, Path | Format-Table -AutoSize | Out-String |
    Tee-Object -FilePath (Join-Path $Out 'processos.txt') | Write-Host

# The claude-cli:// links (docs/restauro.md, "No Windows"), on the installed core and the running app: turned on the way
# Settings does it; a link launched the way the registry launches it opens a tab in the folder the link names, and a link
# that is not one, or that breaks out of its quotes, opens nothing; turned off, the registry and Claude Code's settings
# are as they were. Turned on again, to see it survive the update below and to be undone by the uninstaller.
$linksProblemas = @()
$linksLinhas = @()
$chaveLinks = 'HKCU:\Software\Classes\claude-cli'
$settingsDoClaude = Join-Path $env:CLAUDE_CONFIG_DIR 'settings.json'
function Link-Core([string[]]$argumentos) {
    $saida = (& $cli @argumentos 2>&1 | Out-String)
    $global:LinksSaida = $saida
    try { $saida | ConvertFrom-Json } catch { $null }
}
function Link-Comando { try { (Get-Item "$chaveLinks\shell\open\command" -ErrorAction Stop).GetValue('') } catch { $null } }
function Link-Abas { (& $cli nova --listar 2>&1 | Out-String) }
# The workspace that holds the tab of a folder, in what `keep nova --listar` printed (workspaces flush left, tabs indented).
function Link-Onde([string]$listagem, [string]$folha) {
    $ws = ''
    foreach ($linha in ($listagem -split "`r?`n")) {
        if (-not $linha) { continue }
        if ($linha -notmatch '^\s') { $ws = $linha.Trim() } elseif ($linha -like "*$folha*") { return $ws }
    }
    return ''
}
if (Test-Path $cli) {
    $settingsAntesDosLinks = Get-Content $settingsDoClaude -Raw
    $comandoAntesDosLinks = Link-Comando
    $linksLinhas += "antes: registro = $comandoAntesDosLinks"
    $estado = Link-Core @('links', 'conferir', '--json')
    if ($null -eq $estado -or $estado.ligado) { $linksProblemas += "antes de ligar, conferir diz: $LinksSaida" }

    $ligado = Link-Core @('links', 'instalar', '--app', $app, '--json')
    $comando = Link-Comando
    $linksLinhas += "ligado: $LinksSaida".Trim()
    $linksLinhas += "registro = $comando"
    if ($null -eq $ligado -or -not $ligado.ligado -or -not $ligado.completo) { $linksProblemas += "instalar não deixou tudo no lugar: $LinksSaida" }
    $achou = [regex]::Match([string]$comando, '^"(.+)" --open-uri "%1"$')
    if (-not $achou.Success -or ((Resolve-Path -LiteralPath $achou.Groups[1].Value).Path -ne (Resolve-Path -LiteralPath $app).Path)) {
        $linksProblemas += "o registro não abre o Keep: $comando"
    }
    if ((Get-Content $settingsDoClaude -Raw) -notmatch '"disableDeepLinkRegistration":\s*"disable"') {
        $linksProblemas += 'o settings.json do Claude Code não ficou com disableDeepLinkRegistration'
    }

    # A link as the registry launches it: the program, --open-uri, and the link in quotes. The running app takes it.
    $pastaLink = Join-Path $env:TEMP "keep-links-e2e-$PID"
    New-Item -ItemType Directory -Force $pastaLink | Out-Null
    $folha = Split-Path -Leaf $pastaLink
    $texto = 'oi "mundo" & echo invadido | calc ; $(x)'
    $url = 'claude-cli://open?q=' + [uri]::EscapeDataString($texto) + '&cwd=' + [uri]::EscapeDataString($pastaLink) + '&repo=ttwwnn%2Fkeep'
    Start-Process -FilePath $app -ArgumentList ('--open-uri "' + $url + '"')
    $ate = (Get-Date).AddSeconds(90)
    $abas = ''
    while ((Get-Date) -lt $ate -and $abas -notlike "*$folha*") { Start-Sleep -Milliseconds 500; $abas = Link-Abas }
    $linksLinhas += "abas depois do link: $abas"
    if ($abas -notlike "*$folha*") { $linksProblemas += "o link lançado como o registro faz não abriu a aba em $folha" }
    # The drop-down terminal's workspace (quick) was the last one used, and the sidebar does not show it.
    $onde = Link-Onde $abas $folha
    $linksLinhas += "workspace da aba do link: $onde"
    if ($onde -eq '' -or $onde -eq 'quick') { $linksProblemas += "a aba do link abriu num workspace que não se vê: '$onde'" }

    # Links that must open nothing: another scheme, a folder that climbs out, a link that breaks out of its quotes.
    $antes = Link-Abas
    foreach ($ruim in @('http://open?q=x', 'claude-cli://install-plugin?plugin=x', 'claude-cli://open?cwd=C%3A%5Ca%5C..%5Cb', 'claude-cli://open?cwd=%5C%5Cservidor%5Cshare')) {
        & $cli links abrir $ruim 2>&1 | Out-Null
        if ($LASTEXITCODE -eq 0) { $linksProblemas += "o keep aceitou o link $ruim" }
    }
    Start-Process -FilePath $app -ArgumentList ('--open-uri "claude-cli://open?q=x&cwd=' + [uri]::EscapeDataString($pastaLink) + '" --extra')
    Start-Sleep -Seconds 8
    if ((Link-Abas) -ne $antes) { $linksProblemas += 'um lançamento com argumento a mais abriu uma aba' }

    # By the system, as a browser does: informative, not a failure (the line above is what the registry runs).
    $pastaSistema = Join-Path $env:TEMP "keep-links-e2e-sistema-$PID"
    New-Item -ItemType Directory -Force $pastaSistema | Out-Null
    try { Start-Process ('claude-cli://open?q=oi&cwd=' + [uri]::EscapeDataString($pastaSistema)) } catch { $linksLinhas += "pelo sistema: $_" }
    $folhaSistema = Split-Path -Leaf $pastaSistema
    $ate = (Get-Date).AddSeconds(45)
    $abas = ''
    while ((Get-Date) -lt $ate -and $abas -notlike "*$folhaSistema*") { Start-Sleep -Milliseconds 500; $abas = Link-Abas }
    $linksLinhas += "pelo sistema (ShellExecute): $(if ($abas -like "*$folhaSistema*") { 'abriu a aba' } else { 'não abriu a aba' })"

    # Off: everything as it was.
    $desligado = Link-Core @('links', 'remover', '--json')
    $linksLinhas += "desligado: $LinksSaida".Trim()
    if ($null -eq $desligado -or $desligado.ligado) { $linksProblemas += "remover deixou ligado: $LinksSaida" }
    if ((Link-Comando) -ne $comandoAntesDosLinks) { $linksProblemas += "o registro não voltou: $(Link-Comando)" }
    if ($null -eq $comandoAntesDosLinks -and (Test-Path $chaveLinks)) { $linksProblemas += 'a chave claude-cli não existia e continua lá' }
    if ((Get-Content $settingsDoClaude -Raw) -ne $settingsAntesDosLinks) { $linksProblemas += 'o settings.json do Claude Code não voltou ao que era' }

    $ligado = Link-Core @('links', 'instalar', '--app', $app, '--json')
    if ($null -eq $ligado -or -not $ligado.ligado) { $linksProblemas += "religar falhou: $LinksSaida" }
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $pastaLink, $pastaSistema
} else {
    $linksProblemas += 'sem o keep.exe instalado'
}
$linksResumo = if ($linksProblemas.Count -eq 0) { 'ok' } else { 'FALHOU: ' + ($linksProblemas -join '; ') }
Set-Content -Path (Join-Path $Out 'links.txt') -Value (@("links: $linksResumo") + $linksLinhas)
Write-Host "==> links: $linksResumo"
$linksLinhas | ForEach-Object { Write-Host "    $_" }

# An update with the daemon running: the app closes, the installer runs over
# it, and the daemon — with the tabs in it — must still be there afterwards,
# running from the copy the installer moved aside.
Stop-Process -Id $keep.Id -Force -ErrorAction SilentlyContinue
$daemon = Get-Process keepd -ErrorAction SilentlyContinue | Select-Object -First 1
$update = 'sem daemon para conferir'
if ($daemon) {
    Write-Host "==> atualizando por cima, com o keepd $($daemon.Id) rodando"
    $p = Start-Process -FilePath $Installer -ArgumentList '/S' -PassThru -Wait
    $alive = Get-Process -Id $daemon.Id -ErrorAction SilentlyContinue
    $aside = Get-ChildItem (Join-Path $dir 'bin') -Filter 'keepd.antigo-*.exe' -ErrorAction SilentlyContinue
    $tabs = if (Test-Path $cli) { (& $cli ls 2>&1) -join "`n" } else { '' }
    $update = "instalador saiu com $($p.ExitCode); keepd vivo: $([bool]$alive); copia antiga: $([bool]$aside); novo keepd.exe: $(Test-Path (Join-Path $dir 'bin\keepd.exe'))"
    Write-Host $update
    Write-Host $tabs
    $kept = $tabs -and ($tabs -notmatch 'no workspaces')
    $update += "; abas mantidas: $kept"
    if ($p.ExitCode -ne 0 -or -not $alive -or -not $aside -or -not $kept -or -not (Test-Path (Join-Path $dir 'bin\keepd.exe'))) {
        $update = "FALHOU: $update"
    }
}
Set-Content -Path (Join-Path $Out 'atualizacao.txt') -Value $update

# The links survive the update, and the uninstaller puts the registry and Claude Code's settings back.
$linksDepois = @()
if (Test-Path $cli) {
    $estado = Link-Core @('links', 'conferir', '--json')
    if ($null -eq $estado -or -not $estado.ligado) { $linksDepois += "depois da atualização os links não estão ligados: $LinksSaida" }
}
$desinstalador = Join-Path $dir 'uninstall.exe'
if (Test-Path $desinstalador) {
    Write-Host '==> desinstalando'
    Get-Process keepd -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Process -FilePath $desinstalador -ArgumentList @('/S', "_?=$dir") -Wait
    if ((Link-Comando) -ne $comandoAntesDosLinks) { $linksDepois += "depois de desinstalar o registro não voltou: $(Link-Comando)" }
    if ((Get-Content $settingsDoClaude -Raw) -ne $settingsAntesDosLinks) { $linksDepois += 'depois de desinstalar o settings.json do Claude Code não voltou' }
} else {
    $linksDepois += 'sem uninstall.exe para o desinstalador'
}
$linksDepoisResumo = if ($linksDepois.Count -eq 0) { 'ok' } else { 'FALHOU: ' + ($linksDepois -join '; ') }
Add-Content -Path (Join-Path $Out 'links.txt') -Value "depois da atualização e da desinstalação: $linksDepoisResumo"
Write-Host "==> links, atualização e desinstalação: $linksDepoisResumo"

# Leaving: this run's daemon, by the pipe name it was given — every keepd
# here is this run's.
Get-Process keepd -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

if (-not (Test-Path $env:KEEP_E2E_REPORT)) {
    $log = Join-Path $env:LOCALAPPDATA 'Keep\keepd.log'
    if (Test-Path $log) { Write-Host "keepd.log: $(Get-Content $log -Raw)" }
    throw "o app não entregou o relatório em $TimeoutSeconds s"
}
$report = Get-Content $env:KEEP_E2E_REPORT -Raw | ConvertFrom-Json
$report.steps | Format-Table name, ok, ms, detail -AutoSize | Out-String -Width 220 | Write-Host
# The table cuts what does not fit; a step that failed says all of it.
$report.steps | Where-Object { -not $_.ok } | ForEach-Object {
    Write-Host "==> FALHOU: $($_.name)"
    Write-Host "    $($_.detail)"
}
if (-not $report.ok) { throw 'o roteiro do app falhou' }
if ($update -like 'FALHOU*') { throw "a atualização com o daemon rodando falhou: $update" }
if ($lixeira -like 'FALHOU*') { throw "a worktree não foi para a Lixeira: $lixeira" }
if ($barraResumo -like 'FALHOU*') { throw "a barra, vista de fora: $barraResumo" }
if ($linksResumo -like 'FALHOU*') { throw "os links claude-cli://: $linksResumo" }
if ($linksDepoisResumo -like 'FALHOU*') { throw "os links claude-cli:// na atualização e na desinstalação: $linksDepoisResumo" }
Write-Host '==> ok'
