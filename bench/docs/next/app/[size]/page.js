import { notFound } from 'next/navigation';
import { Copy } from '../../parts/Copy.js';
import { Search } from '../../parts/Search.js';
import { doc as find } from '../../../doc.js';

export const revalidate = 60;
export const generateStaticParams = () => [{ size: 'small' }, { size: 'large' }, { size: 'large-lazy' }];

export default async function Page({ params }) {
	const [size, lazy] = (await params).size.split('-');
	const doc = find(size) ?? notFound();
	return (
		<>
			<title>{doc.title}</title>
			<header>
				<strong>Docs</strong>
				<Search titles={doc.sections.map(({ id, title }) => [id, title])} />
			</header>
			<main>
				<h1>{doc.title}</h1>
				<div className={lazy && 'lazy'}>
					{doc.sections.map((section) => (
						<section id={section.id} key={section.id}>
							<h2>{section.title}</h2>
							{section.paragraphs.map((text, i) => <p key={i}>{text}</p>)}
							<ul>{section.items.map((item, i) => <li key={i}>{item}</li>)}</ul>
							<pre><code>{section.code}</code></pre>
							<Copy text={section.code} />
							<table><tbody>{section.rows.map((row, i) => <tr key={i}>{row.map((cell, i) => <td key={i}>{cell}</td>)}</tr>)}</tbody></table>
						</section>
					))}
				</div>
			</main>
		</>
	);
}
