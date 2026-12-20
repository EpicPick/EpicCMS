// « Région EpicCMS » for Shopping Experiences: a block with one element whose only
// setting is the EpicCMS content path (and the blocks field, `body` by default).
// Built by Shopware: bin/build-administration.sh after installing the plugin.
import frFR from './snippet/fr-FR.json';
import enGB from './snippet/en-GB.json';
import deDE from './snippet/de-DE.json';

const { Component, Locale, Mixin } = Shopware;

Locale.extend('fr-FR', frFR);
Locale.extend('en-GB', enGB);
Locale.extend('de-DE', deDE);

Component.register('sw-cms-el-epic-region', {
    template: `
        <div class="sw-cms-el-epic-region" style="padding:24px;border:1px dashed #8b7bff;border-radius:8px;text-align:center">
            <strong>{{ $tc('epic-region.title') }}</strong>
            <div style="font-family:monospace;margin-top:6px">{{ element.config.path.value }}</div>
        </div>`,
    mixins: [Mixin.getByName('cms-element')],
    created() {
        this.initElementConfig('epic-region');
    },
});

Component.register('sw-cms-el-config-epic-region', {
    template: `
        <div class="sw-cms-el-config-epic-region">
            <sw-text-field v-model:value="element.config.path.value" :label="$tc('epic-region.path')"
                :help-text="$tc('epic-region.pathHelp')" placeholder="/promo/noel"/>
            <sw-text-field v-model:value="element.config.field.value" :label="$tc('epic-region.field')"/>
        </div>`,
    mixins: [Mixin.getByName('cms-element')],
    created() {
        this.initElementConfig('epic-region');
    },
});

Component.register('sw-cms-el-preview-epic-region', {
    template: '<div class="sw-cms-el-preview-epic-region" style="padding:12px;font-weight:600">EpicCMS</div>',
});

Component.register('sw-cms-block-epic-region', {
    template: '<div class="sw-cms-block-epic-region"><slot name="content"></slot></div>',
});

Component.register('sw-cms-preview-epic-region', {
    template: '<div class="sw-cms-preview-epic-region" style="padding:16px;text-align:center;font-weight:600">EpicCMS</div>',
});

const cms = Shopware.Service('cmsService');

cms.registerCmsElement({
    name: 'epic-region',
    label: 'epic-region.title',
    component: 'sw-cms-el-epic-region',
    configComponent: 'sw-cms-el-config-epic-region',
    previewComponent: 'sw-cms-el-preview-epic-region',
    defaultConfig: {
        path: { source: 'static', value: '/' },
        field: { source: 'static', value: 'body' },
    },
});

cms.registerCmsBlock({
    name: 'epic-region',
    label: 'epic-region.title',
    category: 'text',
    component: 'sw-cms-block-epic-region',
    previewComponent: 'sw-cms-preview-epic-region',
    defaultConfig: { marginBottom: '20px', marginTop: '20px', sizingMode: 'boxed' },
    slots: { content: 'epic-region' },
});
