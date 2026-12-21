import { test } from 'node:test';
import assert from 'node:assert/strict';
import selection from '../vscode/selection.js';

const A = 'aaaaaaaa-1111-2222-3333-444444444444';
const B = 'bbbbbbbb-1111-2222-3333-444444444444';
const uri = id => ({ scheme: 'openai-codex', authority: 'route', path: '/local/' + id });
const tab = id => ({ isActive: true, input: { viewType: selection.editorType, uri: uri(id) } });
function fixture(id) {
    const group = { activeTab: tab(id) };
    const window = { state: { focused: true }, tabGroups: { activeTabGroup: group } };
    const calls = [];
    const draws = [];
    const tracker = selection.follow(() => selection.selected(window), (thread, publish) => {
        const sub = { thread, publish, closed: false };
        calls.push(sub);
        return () => { sub.closed = true; };
    }, (...data) => draws.push(data));
    tracker.refresh();
    return { group, window, calls, draws, ...tracker };
}

test('only the active local OpenAI chat editor is eligible', () => {
    assert.equal(selection.localId(uri(A.toUpperCase())), A);
    assert.equal(selection.localId({ ...uri(A), query: 'hostId=local' }), A);
    for (const override of [{ scheme: 'file' }, { authority: 'external' }, { path: '/extension/panel/new' },
        { path: '/local/' + A + '/diff' }, { fragment: 'x' }, { query: 'temporary-chat' },
        { query: 'hostId=remote' }, { query: 'hostId=local&hostId=remote' }, { path: '/local/..' }]) {
        assert.equal(selection.localId({ ...uri(A), ...override }), undefined);
    }
    const f = fixture(A);
    f.group.activeTab.input.viewType = 'another.editor';
    f.refresh();
    assert.ok(f.calls[0].closed);
    assert.deepEqual(f.draws.at(-1), []);
});

test('independent windows, background activity, focus loss and reactivation', () => {
    const left = fixture(A), right = fixture(B);
    left.calls[0].publish(10);
    right.calls[0].publish(27);
    assert.deepEqual(left.draws.at(-1), [A, 10]);
    assert.deepEqual(right.draws.at(-1), [B, 27]);
    left.window.state.focused = false;
    left.refresh();
    left.calls[0].publish(50);
    assert.deepEqual(left.draws.at(-1), []);
    left.window.state.focused = true;
    left.refresh();
    assert.equal(left.calls[1].thread, A);
    left.dispose();
    right.dispose();
    assert.ok(left.calls.every(c => c.closed) && right.calls.every(c => c.closed));
});

test('late responses after A -> B -> A or a tab close are discarded', () => {
    const f = fixture(A);
    f.group.activeTab = tab(B);
    f.calls[0].publish('race before tab event');
    f.refresh();
    assert.equal(f.calls.length, 2);
    f.group.activeTab = tab(A);
    f.refresh();
    f.calls[2].publish(20);
    f.calls[1].publish(30);
    f.calls[0].publish(40);
    assert.deepEqual(f.draws.at(-1), [A, 20]);
    f.group.activeTab = undefined;
    f.refresh();
    f.calls[2].publish(50);
    assert.deepEqual(f.draws.at(-1), []);
});
