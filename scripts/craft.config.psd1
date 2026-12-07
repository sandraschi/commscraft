# craft.config.psd1 - per-repo settings for start.ps1 and scripts\release.ps1.
# Standard: standards\rust-artcraft\CRAFT_START_AND_RELEASE.md
# Smoke arguments: {db} becomes a throwaway database path. Empty list = no such smoke.
@{
    Name        = 'commscraft'
    Display     = 'CommsCraft'
    AppPackage  = 'commscraft-app'
    AppBin      = 'commscraft'
    AppSmoke    = @('--smoke')
    CliPackage  = 'commscraft-mcp'
    CliBin      = 'commscraft-mcp'
    CliSmoke    = @('--db', '{db}', 'status', '--json')
    McpPackage  = 'commscraft-mcp'
    McpBin      = 'commscraft-mcp'
    McpArgs     = @('--mcp')
    McpSmoke    = @('--mcp')
    Installer   = $true
    Mcpb        = $false
}
