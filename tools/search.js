const input=document.querySelector('#search');
const results=document.querySelector('#results');
const nav=document.querySelector('nav');
const statusLine=document.querySelector('#status');
const sections=Array.from(document.querySelectorAll('.chapter'));
function findPages(){
 const q=input.value.toLocaleLowerCase('ru').trim();
 const matches=q ? sections.filter(s=>s.textContent.toLocaleLowerCase('ru').includes(q)) : [];
 nav.hidden=Boolean(q);
 results.replaceChildren();
 statusLine.textContent=q?'Найдено разделов — '+matches.length:'';
 for(const item of matches){
   const a=document.createElement('a');
   a.href='#'+item.id;
   a.textContent=item.dataset.chapter+' · '+item.querySelector('h2').textContent;
   results.append(a);
 }
}
input.addEventListener('input',findPages);
input.addEventListener('keydown',e=>{
 if(e.key==='Escape'){input.value='';findPages()}
 if(e.key==='Enter'){results.querySelector('a')?.click()}
});
document.querySelector('#print').addEventListener('click',()=>window.print());
window.addEventListener('hashchange',()=>{
 for(const a of document.querySelectorAll('aside a')) a.classList.toggle('chosen',a.hash===location.hash);
});
