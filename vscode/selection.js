'use strict';

const editorType = 'chatgpt.conversationEditor';
const uuid = /^[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}$/i;

function localId(uri) {
    if (!uri || uri.scheme !== 'openai-codex' || uri.authority !== 'route' ||
        uri.fragment || (uri.query && uri.query !== 'hostId=local')) return;
    if (!uri.path.startsWith('/local/')) return;
    const id = uri.path.slice('/local/'.length);
    if (uuid.test(id)) return id.toLowerCase();
}

function selected(window) {
    if (!window.state.focused) return;
    const tab = window.tabGroups.activeTabGroup.activeTab;
    if (!tab?.isActive || tab.input?.viewType !== editorType) return;
    return localId(tab.input.uri);
}

// Each VS Code window owns its own instance. A new subscription object is
// required even for A -> B -> A, where comparing IDs alone admits stale data.
function follow(getId, subscribe, render) {
    let current;
    function stop() {
        const previous = current;
        current = undefined;
        previous?.dispose?.();
        render();
    }
    function refresh() {
        const id = getId();
        if (id === current?.id) return;
        stop();
        if (!id) return;
        const subscription = { id };
        current = subscription;
        subscription.dispose = subscribe(id, data => {
            if (current !== subscription) return;
            if (getId() !== id) return refresh();
            render(id, data);
        });
    }
    return { refresh, dispose: stop };
}

module.exports = { editorType, uuid, localId, selected, follow };
