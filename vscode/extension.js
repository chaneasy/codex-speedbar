'use strict';
const vscode = require('vscode');
const { spawn } = require('node:child_process');
const { createInterface } = require('node:readline');
const { editorType, uuid, selected, follow } = require('./selection');

const zh = vscode.env.language.startsWith('zh');
const label = (en, cn) => zh ? cn : en;

function subscribe(exe, id, publish) {
    const child = spawn(exe, ['--editor-stdio', zh ? 'zh' : 'en'], {
        windowsHide: true, stdio: ['pipe', 'pipe', 'ignore']
    });
    const reader = createInterface({ input: child.stdout });
    let stopped = false;
    let timer;
    function dispose() {
        stopped = true;
        clearTimeout(timer);
        reader.close();
        child.stdin.end();
        child.kill();
    }
    function fail() {
        if (stopped) return;
        dispose();
        publish({ speed: label('Unavailable', '不可用'), detail: label('Could not start the local meter.', '无法启动本地速度计。') });
    }
    child.once('error', fail);
    child.once('exit', fail);
    child.stdin.on('error', fail);
    reader.on('error', fail);
    function sample() {
        timer = setTimeout(fail, 5000);
        child.stdin.write(id + '\n');
    }
    reader.on('line', line => {
        if (stopped) return;
        clearTimeout(timer);
        let result;
        try { result = JSON.parse(line); } catch { return fail(); }
        publish(result);
        if (!stopped) timer = setTimeout(sample, 500);
    });
    sample();
    return dispose;
}

function display(item, id, metrics) {
    if (!metrics) return item.hide();
    const parts = ['$(dashboard) ' + label('Codex tab ', 'Codex 标签页 ') + metrics.speed];
    const lines = ['Codex · ' + id, metrics.detail];
    if (metrics.tokens) {
        parts.push(label('Cache ', '缓存 ') + metrics.hit, metrics.tokens + ' tokens');
        lines.push(label('Input / output', '输入 / 输出') + '  ' + metrics.input + ' / ' + metrics.output,
            label('Turns / requests', '问答 / 请求') + '  ' + metrics.turns + ' / ' + metrics.requests,
            label('First token / duration', '首字延迟 / 耗时') + '  ' + metrics.first + ' / ' + metrics.duration);
    }
    item.text = parts.join('  ·  ');
    item.tooltip = lines.join('\n');
    item.show();
}

async function openThread() {
    if (!vscode.extensions.getExtension('openai.chatgpt')) {
        return vscode.window.showWarningMessage(label('Install the OpenAI Codex extension first.', '请先安装 OpenAI 的 Codex 扩展。'));
    }
    const value = await vscode.window.showInputBox({
        title: label('Open a local Codex chat', '打开本地 Codex 会话'),
        prompt: label('Paste the thread ID from Codex', '请粘贴 Codex 会话 ID'),
        validateInput: text => uuid.test(text.trim()) ? undefined : label('Enter a full thread UUID.', '请输入完整的会话 UUID。')
    });
    if (!value) return;
    const uri = vscode.Uri.from({ scheme: 'openai-codex', authority: 'route', path: '/local/' + value.trim().toLowerCase() });
    await vscode.commands.executeCommand('vscode.openWith', uri, editorType, { preview: false });
}

function activate(context) {
    const { window, workspace } = vscode;
    const platform = process.platform === 'darwin' ? 'macos' : 'windows-' + process.arch;
    const exe = context.asAbsolutePath('bin/' + platform + (process.platform === 'win32' ? '/speedbar.exe' : '/speedbar'));
    const item = window.createStatusBarItem('codex-speedbar', vscode.StatusBarAlignment.Right, 50);
    item.name = 'Codex Speedbar';
    const tracker = follow(() => {
        if (process.platform !== 'darwin' && !(process.platform === 'win32' && ['x64', 'arm64'].includes(process.arch))) return;
        if (vscode.env.remoteName || (process.platform === 'win32' && workspace.getConfiguration('chatgpt').get('runCodexInWindowsSubsystemForLinux'))) return;
        return selected(window);
    }, (id, publish) => subscribe(exe, id, publish), (id, metrics) => display(item, id, metrics));
    context.subscriptions.push(item, tracker,
        window.tabGroups.onDidChangeTabs(tracker.refresh),
        window.tabGroups.onDidChangeTabGroups(tracker.refresh),
        window.onDidChangeWindowState(tracker.refresh),
        workspace.onDidChangeConfiguration(tracker.refresh),
        vscode.commands.registerCommand('speedbar.openThread', openThread));
    tracker.refresh();
}
module.exports = { activate };
