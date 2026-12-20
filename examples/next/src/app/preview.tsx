'use client';
import { useEffect, useRef, useState } from 'react';
import { EPIC_SCHEMA_VERSIONS, type EpicContentTypes } from '../epiccms';
import { Blocks, renderers, type PageData } from '../components/blocks';

type Data = PageData<EpicContentTypes['page']>;
interface Bridge { refresh(): void }
interface Sdk {
  createEpicCMS(options: { space: string; components: object; versions: object }): {
    preview(options: object): Bridge | null;
  };
}

/** Incremental preview: re-renders from editor snapshots without reloading. */
export function Preview({ cms, space }: { cms: string; space: string }) {
  const [data, setData] = useState<Data | null>(null);
  const bridge = useRef<Bridge | null>(null);
  useEffect(() => {
    let active = true;
    // The SDK is served by EpicCMS itself: no npm dependency, same version as the editor.
    import(/* webpackIgnore: true */ `${cms}/sdk/preview-bridge.js`).then((sdk: Sdk) => {
      if (!active) return;
      const site = sdk.createEpicCMS({ space, components: { ...renderers, site_theme: true }, versions: { ...EPIC_SCHEMA_VERSIONS, site_theme: [1] } });
      bridge.current = site.preview({
        cmsOrigin: cms,
        incremental: true,
        framework: 'next',
        async onInit(ctx: { fetchDraft(): Promise<{ data: Data }> }) {
          setData((await ctx.fetchDraft()).data);
        },
        async onContentUpdated(doc: { fields: Data['content'] }, payload: { saved: boolean }, ctx: { fetchDraft(): Promise<{ data: Data }> }) {
          setData((d) => d && { ...d, content: doc.fields });
          // Newly picked assets are resolved once the draft is saved.
          if (payload.saved) {
            const { references } = (await ctx.fetchDraft()).data;
            setData((d) => d && { ...d, references });
          }
        },
      });
    });
    return () => { active = false; };
  }, [cms, space]);
  useEffect(() => { bridge.current?.refresh(); }, [data]);
  if (!data) return <p className="loading">Connexion à l’éditeur…</p>;
  return <Blocks blocks={data.content.body} refs={data.references ?? {}} />;
}
