import { useState } from 'react';

export default function App() {
	const [tasks, setTasks] = useState(['ชงกาแฟ']);
	const [name, setName] = useState('');

	function add(event) {
		event.preventDefault();
		setTasks([...tasks, name]);
		setName('');
	}

	return (
		<>
			<form onSubmit={add}>
				<input
					value={name}
					onChange={(event) => setName(event.target.value)}
					aria-label="งานใหม่"
					required
				/>
				<button>เพิ่ม</button>
			</form>
			<ul>
				{tasks.map((task, index) => (
					<li key={index}>{task}</li>
				))}
			</ul>
		</>
	);
}
