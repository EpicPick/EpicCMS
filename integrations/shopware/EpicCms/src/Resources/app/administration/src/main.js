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

// Resolve published regions on the server. Never pass Delivery credentials to the browser.
Component.register('epic-region-link', {
    inject: ['loginService'],
    props: { productNumber: String, categoryId: String },
    data: () => ({ url: null }),
    computed: {
        reference() { return this.productNumber || this.categoryId; },
    },
    watch: {
        reference: {
            immediate: true,
            async handler(value) {
                this.url = null;
                if (!value) return;
                try {
                    const { data } = await Shopware.Application.getContainer('init').httpClient.post(
                        '_action/epiccms/connection',
                        { productNumber: this.productNumber, categoryId: this.categoryId },
                        { headers: { Authorization: `Bearer ${this.loginService.getToken()}` } },
                    );
                    if (this.reference === value && data.ok) this.url = data.url;
                } catch { /* No configuration access or no matching region. */ }
            },
        },
    },
    template: `<a v-if="url" class="epic-region-link" :href="url" target="_blank" rel="noopener noreferrer">{{ $tc('epic-region.edit') }}</a>`,
});

Component.override('sw-product-detail', {
    template: `{% block sw_product_detail_actions_abort %}
        <epic-region-link v-if="product" :product-number="product.productNumber"/>
        {% parent %}
    {% endblock %}`,
});
Component.override('sw-category-detail', {
    template: `{% block sw_category_smart_bar_abort %}
        <epic-region-link v-if="category" :category-id="category.id"/>
        {% parent %}
    {% endblock %}`,
});

Component.register('epic-connection', {
    inject: ['loginService'],
    props: { path: { type: String, default: null } },
    data: () => ({ busy: false, result: null }),
    computed: {
        salesChannelId() {
            let parent = this.$parent;
            while (parent && parent.currentSalesChannelId === undefined) parent = parent.$parent;
            return parent?.currentSalesChannelId || null;
        },
    },
    watch: {
        path() { this.result = null; },
        salesChannelId() { this.result = null; },
    },
    template: `
        <div class="epic-connection">
            <sw-button :disabled="busy" @click="test">{{ $tc('epic-region.test') }}</sw-button>
            <span v-if="result" role="status">
                {{ $tc(result.ok ? 'epic-region.ok' : 'epic-region.error') }}
                <a v-if="result.ok" :href="result.url" target="_blank" rel="noopener noreferrer">{{ $tc('epic-region.edit') }}</a>
            </span>
        </div>`,
    methods: {
        async test() {
            const { path, salesChannelId } = this;
            this.busy = true;
            this.result = null;
            try {
                const { data } = await Shopware.Application.getContainer('init').httpClient.post(
                    '_action/epiccms/connection', { path, salesChannelId },
                    { headers: { Authorization: `Bearer ${this.loginService.getToken()}` } },
                );
                if (path === this.path && salesChannelId === this.salesChannelId) this.result = data;
            } catch {
                this.result = { ok: false };
            } finally {
                this.busy = false;
            }
        },
    },
});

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
            <epic-connection :path="element.config.path.value"/>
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
