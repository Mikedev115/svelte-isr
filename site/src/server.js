import { render } from 'svelte/server';
import Doc from './Doc.svelte';
import IsrSim from './IsrSim.svelte';
import Landing from './Landing.svelte';
import LoadSim from './LoadSim.svelte';
import Tasks from './examples/Tasks.svelte';

const islands = { IsrSim, LoadSim, Tasks };

export const landing = (props) => page(Landing, props);
export const doc = (props) => page(Doc, props);

function page(component, props) {
	const { head, body } = render(component, { props });
	const filled = body.replace(
		/(<div[^>]* data-island="(\w+)"[^>]*>)(<\/div>)/g,
		(_, open, name, close) => open + render(islands[name]).body + close
	);
	return { head, body: filled };
}
