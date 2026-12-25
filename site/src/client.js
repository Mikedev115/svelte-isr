import './site.css';
import { hydrate } from 'svelte';
import IsrSim from './IsrSim.svelte';
import Bill from './examples/Bill.svelte';
import Menu from './examples/Menu.svelte';
import Tasks from './examples/Tasks.svelte';

// only the parts that move need JavaScript, the rest of the page is plain HTML
const islands = { Bill, IsrSim, Menu, Tasks };
for (const target of document.querySelectorAll('[data-island]')) {
	hydrate(islands[target.dataset.island], { target });
}
