import './site.css';
import './landing.css';
import { hydrate } from 'svelte';
import IsrSim from './IsrSim.svelte';
import LoadSim from './LoadSim.svelte';
import Tasks from './examples/Tasks.svelte';

// only the parts that move need JavaScript, the rest of the page is plain HTML
const islands = { IsrSim, LoadSim, Tasks };
for (const target of document.querySelectorAll('[data-island]')) {
	hydrate(islands[target.dataset.island], { target });
}
