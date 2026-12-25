'use client';
import Image from 'next/image';
import { useState } from 'react';

export default function Shop({ products }) {
	const [cart, setCart] = useState(0);
	return (
		<>
			<header>
				<h1>ร้านกาแฟ</h1>
				<span>ตะกร้า {cart}</span>
			</header>
			<main>
				{products.map((product, i) => (
					<article key={product.id}>
						<Image
							src={`/photos/${product.id}.jpg`}
							alt={product.name}
							width={2000}
							height={1500}
							sizes="(min-width: 900px) 25vw, 50vw"
							preload={i < 2}
						/>
						<h2>{product.name}</h2>
						<p>{product.price} บาท</p>
						<button onClick={() => setCart((n) => n + 1)}>ใส่ตะกร้า</button>
					</article>
				))}
			</main>
		</>
	);
}
