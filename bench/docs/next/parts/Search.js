'use client';
import { useRef, useState } from 'react';

export function Search({ titles }) {
	const dialog = useRef(null);
	const [query, setQuery] = useState('');
	const found = titles.filter(([, title]) => title.toLowerCase().includes(query.toLowerCase())).slice(0, 8);
	return (
		<>
			<button className="search" onClick={() => dialog.current.showModal()}>Search</button>
			<dialog ref={dialog}>
				<input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search" />
				{found.map(([id, title]) => <p key={id}><a href={`#${id}`} onClick={() => dialog.current.close()}>{title}</a></p>)}
			</dialog>
		</>
	);
}
