import { error } from '@sveltejs/kit';
import { doc } from '../../../../doc.js';

export const prerender = true;
export const entries = () => [{ size: 'small' }, { size: 'large' }, { size: 'large-lazy' }];
export function load({ params }) {
	const [size, lazy] = params.size.split('-');
	return { doc: doc(size) ?? error(404), lazy: !!lazy };
}
