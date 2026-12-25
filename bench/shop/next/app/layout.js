import '../../shop.css';

export const metadata = { title: 'ร้านกาแฟ' };

export default function Layout({ children }) {
	return (
		<html lang="th">
			<body>{children}</body>
		</html>
	);
}
