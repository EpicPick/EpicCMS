import { notFound } from 'next/navigation';
import { Blocks } from '../../components/blocks';
import { config, page } from '../../lib/cms';
import { Preview } from '../preview';

type Props = {
  params: Promise<{ slug?: string[] }>;
  searchParams: Promise<Record<string, string | string[] | undefined>>;
};

export default async function Page({ params, searchParams }: Props) {
  const { slug } = await params;
  if ((await searchParams).epic_preview) {
    // Inside the editor: the draft is loaded in the browser with the preview token.
    const { cms, space } = config();
    return <Preview cms={cms} space={space} />;
  }
  const data = await page(`/${(slug ?? []).map(encodeURIComponent).join('/')}`);
  if (!data) notFound();
  return (
    <>
      {!data.content.body?.length && <h1>{data.content.title}</h1>}
      <Blocks blocks={data.content.body} refs={data.references ?? {}} />
    </>
  );
}
