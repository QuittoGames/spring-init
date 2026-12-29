@echo off
chcp 65001 >nul
setlocal

rem ============================================================
rem  install.bat - spring-init
rem
rem  1. Compila o projeto em release (quando o linker do MSVC esta
rem     disponivel; senao usa o binario ja existente)
rem  2. Copia spring-init.exe para %USERPROFILE%\.cargo\bin
rem     (diretorio padrao do Rust para binarios de usuario -
rem     o equivalente ao /bin do Linux - e ja presente no PATH)
rem  3. Garante que esse diretorio esta no PATH do usuario (HKCU)
rem
rem  Depois: abra um NOVO terminal e use "spring-init".
rem  Reverter: delete %USERPROFILE%\.cargo\bin\spring-init.exe.
rem ============================================================

set "SRC_DIR=%~dp0"
set "BIN_DIR=%USERPROFILE%\.cargo\bin"
if defined CARGO_HOME set "BIN_DIR=%CARGO_HOME%\bin"
set "DST_EXE=%BIN_DIR%\spring-init.exe"

rem O build so roda se o linker do MSVC estiver disponivel.
rem Sem ele, mantemos o binario ja existente (evita travar a instalacao
rem em terminais que nao tem o ambiente do Visual Studio carregado).
where link.exe >nul 2>&1
if errorlevel 1 (
    echo [1/3] AVISO: link.exe do MSVC nao esta no PATH.
    echo        Pulando o build e usando o binario ja existente.
    echo        Para atualizar: rode "cargo build --release" em um terminal
    echo        onde a compilacao funcione, e rode este script de novo.
    goto :skip_build
)

echo [1/3] Compilando em release...
cargo build --release --manifest-path "%SRC_DIR%Cargo.toml"
if errorlevel 1 (
    echo ERRO: cargo build --release falhou. Corrija a compilacao e rode de novo.
    exit /b 1
)

:skip_build

set "SRC_EXE=%SRC_DIR%target\release\spring-init.exe"
if not exist "%SRC_EXE%" (
    echo ERRO: binario nao encontrado: %SRC_EXE%
    echo        Compile primeiro com: cargo build --release
    exit /b 1
)

echo [2/3] Instalando em %BIN_DIR% ...
if not exist "%BIN_DIR%" mkdir "%BIN_DIR%"
copy /Y "%SRC_EXE%" "%DST_EXE%" >nul
if errorlevel 1 (
    echo ERRO: nao foi possivel copiar o binario.
    exit /b 1
)

echo [3/3] Garantindo que %BIN_DIR% esta no PATH do usuario...
powershell -NoProfile -ExecutionPolicy Bypass -Command "$u=[Environment]::GetEnvironmentVariable('Path','User'); $d='%BIN_DIR%'; if([string]::IsNullOrEmpty($u)){[Environment]::SetEnvironmentVariable('Path',$d,'User')} elseif(($u -split ';') -notcontains $d){[Environment]::SetEnvironmentVariable('Path',$u.TrimEnd(';')+';'+$d,'User')}"
if errorlevel 1 (
    echo ERRO: falha ao atualizar o PATH do usuario.
    exit /b 1
)

echo.
echo Instalado com sucesso!
echo   binario  : %DST_EXE%
echo   diretorio: %BIN_DIR% (esta no PATH do usuario)
echo.
echo Abra um NOVO terminal e execute:  spring-init --help
echo Obs: terminais ja abertos nao veem a mudanca de PATH.
exit /b 0
